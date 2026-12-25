// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tables built at run time. The dispatch tests hand `dispatch` the
//! argument array a closure would; the table tests build and call tables
//! through [`Direct`], a mechanism with no foreign code, so all of it runs
//! under Miri. A real mechanism's closures and calls are tested where it
//! lives (`guatiao-libffi`).

use std::sync::Mutex;

use super::*;
use crate::value::convert::{ToValue, TryAsRef};

/// The committed description of the example kinds, read as a value.
fn kinds() -> Vec<Arc<KindDescription>> {
    let text = include_str!("../../../../../examples/greeter_kind/include/greeter_kind.kinds.json");
    let json: serde_json::Value = serde_json::from_str(text).expect("JSON");
    KindDescription::document(&value_of(&json))
        .expect("a description")
        .into_iter()
        .map(Arc::new)
        .collect()
}

fn kind(name: &str) -> Arc<KindDescription> {
    kinds()
        .into_iter()
        .find(|k| k.name() == name)
        .expect("described")
}

fn value_of(json: &serde_json::Value) -> Value {
    match json {
        serde_json::Value::Null => Value::null(),
        serde_json::Value::Bool(b) => Value::from(*b),
        serde_json::Value::Number(n) => match (n.as_u64(), n.as_i64()) {
            (Some(u), _) => Value::from(u),
            (None, Some(i)) => Value::from(i),
            _ => Value::from(
                crate::value::types::Number::try_from(n.as_f64().expect("a float"))
                    .expect("finite"),
            ),
        },
        serde_json::Value::String(s) => Value::from(s.as_str()),
        serde_json::Value::Array(items) => {
            let mut list = List::new();
            for item in items {
                list.push(value_of(item));
            }
            Value::from(list)
        }
        serde_json::Value::Object(entries) => {
            let mut map = Map::new();
            for (k, v) in entries {
                map.set(k.as_str(), value_of(v));
            }
            Value::from(map)
        }
    }
}

/// A greeter, a counter and a wide kind served by one handler, counting
/// what it was asked and what it destroyed.
#[derive(Default)]
struct Served {
    calls: Mutex<usize>,
    destroyed: Mutex<usize>,
}

impl Serve for Served {
    fn call(
        &self,
        ctx: usize,
        kind: &KindDescription,
        slot: usize,
        mut args: Vec<Arg<'_>>,
    ) -> Result<Answer, ProviderError> {
        *self.calls.lock().unwrap() += 1;
        match (kind.name(), kind.slots()[slot].name()) {
            ("greeter", "greet") => {
                let [Arg::Str(name)] = args.as_slice() else {
                    panic!("{args:?}");
                };
                if name.is_empty() {
                    return Err(ProviderError::new(
                        Status::GUATIAO_ERR_BAD_VALUE,
                        "nobody to greet",
                    ));
                }
                if *name == "panic" {
                    panic!("asked to");
                }
                if *name == "text" {
                    return Ok(Answer::Text("not a map".to_string()));
                }
                let mut map = Map::new();
                map.set("greeting", format!("hello, {name} ({ctx})").as_str());
                Ok(Answer::Map(map))
            }
            ("greeter", "shout") => {
                let [Arg::Str(name)] = args.as_slice() else {
                    panic!("{args:?}");
                };
                Ok(Answer::Text(name.to_uppercase()))
            }
            ("greeter", "check") => {
                let Some(Arg::LentMap(config)) = args.pop() else {
                    panic!("a lent map");
                };
                if config.get("name").is_none() {
                    config.set("name", "ana");
                }
                Ok(Answer::Bool(true))
            }
            ("greeter", "greet_from") => {
                let Some(Arg::TakenMap(config)) = args.pop() else {
                    panic!("a taken map");
                };
                let name = config
                    .get("name")
                    .and_then(TryAsRef::<str>::try_as_ref)
                    .unwrap_or("")
                    .to_string();
                drop(config);
                let mut map = Map::new();
                map.set("greeting", format!("hello, {name}").as_str());
                Ok(Answer::Value(Value::from(map)))
            }
            ("greeter", "start") => {
                let Some(Arg::Object(listener)) = args.pop() else {
                    panic!("a taken object");
                };
                drop(listener);
                Err(ProviderError::new(
                    Status::GUATIAO_ERR_UNSUPPORTED,
                    "no conversations here",
                ))
            }
            ("counter", "count") => Ok(Answer::Uint(u64::MAX)),
            ("wide", "echo_i64") => match args.pop() {
                Some(Arg::Int(x)) => Ok(Answer::Int(x)),
                other => panic!("{other:?}"),
            },
            ("wide", "echo_u64") => match args.pop() {
                Some(Arg::Uint(x)) => Ok(Answer::Value(Value::from(x))),
                other => panic!("{other:?}"),
            },
            ("listener", "heard") => Ok(Answer::Nothing),
            (k, s) => panic!("{k}.{s} was not expected"),
        }
    }

    fn destroy(&self, _ctx: usize) {
        *self.destroyed.lock().unwrap() += 1;
    }
}

/// Builds the argument array a closure hands its handler: one address per
/// argument.
fn array(parts: &mut [&mut dyn ArgSlot]) -> Vec<*mut c_void> {
    // Through the trait object, to the argument's own storage.
    parts.iter_mut().map(|p| (**p).address()).collect()
}

trait ArgSlot {
    fn address(&mut self) -> *mut c_void;
}

impl<T> ArgSlot for T {
    fn address(&mut self) -> *mut c_void {
        (self as *mut T).cast()
    }
}

fn ctx(n: usize) -> *mut c_void {
    core::ptr::without_provenance_mut(n)
}

fn greet_through_dispatch(serve: &Served, name: &[u8]) -> (Status, Map, ProviderError) {
    let greeter = kind("greeter");
    let (slot, _) = greeter.slot("greet").expect("a slot");
    let mut c = ctx(7);
    // SAFETY: the bytes outlive the call; `greet` checks them as UTF-8.
    let mut arg = unsafe { Str::from_raw_parts(name.as_ptr(), name.len()) };
    let mut out = Map::carrier(Alloc::rust());
    let mut out_p: *mut Map = &mut out;
    let mut err = ProviderError::none();
    let mut err_p: *mut ProviderError = &mut err;
    let args = array(&mut [&mut c, &mut arg, &mut out_p, &mut err_p]);
    // SAFETY: the array of a call to `greet`: ctx, str, out, err.
    let status = unsafe { dispatch(serve, &greeter, slot, args.as_ptr()) };
    (status, out, err)
}

#[test]
fn a_slot_answers_a_map_and_refuses_through_err() {
    let serve = Served::default();
    let (status, out, _) = greet_through_dispatch(&serve, b"ana");
    assert_eq!(status, Status::GUATIAO_OK);
    assert_eq!(
        out.get("greeting").and_then(TryAsRef::<str>::try_as_ref),
        Some("hello, ana (7)")
    );

    let (status, out, err) = greet_through_dispatch(&serve, b"");
    assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE);
    assert_eq!(err.message(), "nobody to greet");
    assert!(out.is_empty());

    let (status, _, err) = greet_through_dispatch(&serve, &[0xff, 0xfe]);
    assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE);
    assert!(err.message().contains("UTF-8"), "{}", err.message());
    assert_eq!(
        *serve.calls.lock().unwrap(),
        2,
        "the handler never saw the bad text"
    );
}

#[test]
fn a_panic_or_the_wrong_answer_is_a_status() {
    let serve = Served::default();
    let (status, _, err) = greet_through_dispatch(&serve, b"panic");
    assert_eq!(status, Status::GUATIAO_ERR_INTERNAL);
    assert_eq!(err.status, Status::GUATIAO_OK, "nothing written");

    let (status, _, err) = greet_through_dispatch(&serve, b"text");
    assert_eq!(status, Status::GUATIAO_ERR_WRONG_KIND);
    assert!(err.message().contains("text"), "{}", err.message());
}

#[test]
fn a_lent_map_is_completed_in_place() {
    let serve = Served::default();
    let greeter = kind("greeter");
    let (slot, _) = greeter.slot("check").expect("a slot");
    let mut c = ctx(1);
    let mut config = Map::new();
    let mut config_p: *mut Map = &mut config;
    let mut out = false;
    let mut out_p: *mut bool = &mut out;
    let mut err = ProviderError::none();
    let mut err_p: *mut ProviderError = &mut err;
    let args = array(&mut [&mut c, &mut config_p, &mut out_p, &mut err_p]);
    // SAFETY: the array of a call to `check`: ctx, map, out, err.
    let status = unsafe { dispatch(&serve, &greeter, slot, args.as_ptr()) };
    assert_eq!(status, Status::GUATIAO_OK);
    assert!(out);
    assert_eq!(
        config.get("name").and_then(TryAsRef::<str>::try_as_ref),
        Some("ana")
    );
}

#[test]
fn a_taken_map_is_owned_by_the_slot() {
    let serve = Served::default();
    let greeter = kind("greeter");
    let (slot, _) = greeter.slot("greet_from").expect("a slot");
    let mut c = ctx(1);
    let mut config = core::mem::ManuallyDrop::new({
        let mut m = Map::new();
        m.set("name", "bo");
        m
    });
    let mut config_p: *mut Map = &mut *config;
    let mut out = Map::carrier(Alloc::rust());
    let mut out_p: *mut Map = &mut out;
    let mut err = ProviderError::none();
    let mut err_p: *mut ProviderError = &mut err;
    let args = array(&mut [&mut c, &mut config_p, &mut out_p, &mut err_p]);
    // SAFETY: the array of a call to `greet_from`: ctx, a map handed over,
    // out, err. `config` is never dropped here.
    let status = unsafe { dispatch(&serve, &greeter, slot, args.as_ptr()) };
    assert_eq!(status, Status::GUATIAO_OK);
    assert_eq!(
        out.get("greeting").and_then(TryAsRef::<str>::try_as_ref),
        Some("hello, bo")
    );
}

/// A listener's `destroy`: its `ctx` is the test's count.
unsafe extern "C" fn listener_destroy(ctx: *mut c_void) {
    // SAFETY: the `Mutex<usize>` the test made the object's `ctx`.
    *unsafe { &*ctx.cast::<Mutex<usize>>() }.lock().unwrap() += 1;
}

#[test]
fn a_taken_object_is_destroyed_once_when_the_slot_lets_it_go() {
    #[repr(C)]
    struct ListenerTable {
        header: KindHeader,
        destroy: Option<unsafe extern "C" fn(*mut c_void)>,
        heard: Option<unsafe extern "C" fn(*mut c_void, Str) -> Status>,
    }
    let listener = kind("listener");
    let table = ListenerTable {
        header: KindHeader::new(size_of::<ListenerTable>(), listener.floor_hash()),
        destroy: Some(listener_destroy),
        heard: None,
    };
    let serve = Served::default();
    let greeter = kind("greeter");
    let (slot, _) = greeter.slot("start").expect("a slot");
    let mut c = ctx(1);
    let destroyed = Mutex::new(0usize);
    let mut object = ObjectRaw {
        table: (&table as *const ListenerTable).cast(),
        size: size_of::<ListenerTable>(),
        ctx: (&destroyed as *const Mutex<usize>).cast_mut().cast(),
    };
    let mut out = ObjectRaw::null();
    let mut out_p: *mut ObjectRaw = &mut out;
    let mut err = ProviderError::none();
    let mut err_p: *mut ProviderError = &mut err;
    let args = array(&mut [&mut c, &mut object, &mut out_p, &mut err_p]);
    // SAFETY: the array of a call to `start`: ctx, an object handed over,
    // out, err.
    let status = unsafe { dispatch(&serve, &greeter, slot, args.as_ptr()) };
    assert_eq!(status, Status::GUATIAO_ERR_UNSUPPORTED);
    assert_eq!(err.message(), "no conversations here");
    assert_eq!(*destroyed.lock().unwrap(), 1);
}

#[test]
fn a_number_is_narrowed_to_its_slot_or_refused() {
    let serve = Served::default();
    let counter = kind("counter");
    let mut c = ctx(1);
    let mut out = 0i64;
    let mut out_p: *mut i64 = &mut out;
    let args = array(&mut [&mut c, &mut out_p]);
    // SAFETY: the array of a call to `count`: ctx, out.
    let status = unsafe { dispatch(&serve, &counter, 0, args.as_ptr()) };
    assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE, "u64::MAX is no i64");

    let wide = kind("wide");
    let (slot, _) = wide.slot("echo_u64").expect("a slot");
    let mut x = u64::MAX;
    let mut out = 0u64;
    let mut out_p: *mut u64 = &mut out;
    let mut err = ProviderError::none();
    let mut err_p: *mut ProviderError = &mut err;
    let args = array(&mut [&mut c, &mut x, &mut out_p, &mut err_p]);
    // SAFETY: the array of a call to `echo_u64`: ctx, u64, out, err.
    let status = unsafe { dispatch(&serve, &wide, slot, args.as_ptr()) };
    assert_eq!(status, Status::GUATIAO_OK);
    assert_eq!(out, u64::MAX);
}

// --- tables end to end, through a mechanism with no foreign code -------------

/// A [`Mechanism`] whose closures are marker functions, never called as
/// code: its [`Prepared::call`] finds the handler by the marker's address
/// and runs it on the same argument array a real call would hand it. Only
/// [`Caller`] reaches these tables, so the markers' signatures never
/// matter.
#[derive(Default)]
struct Direct {
    made: Registered,
}

struct DirectPrepared {
    made: Registered,
}

/// Each live closure's marker address and handler.
type Registered = Arc<Mutex<Vec<(usize, Arc<SlotHandler>)>>>;

/// Distinct functions, so each closure has an address of its own.
extern "C" fn marker<const J: usize>() {
    core::hint::black_box(J);
}

const MARKERS: [extern "C" fn(); 12] = [
    marker::<0>,
    marker::<1>,
    marker::<2>,
    marker::<3>,
    marker::<4>,
    marker::<5>,
    marker::<6>,
    marker::<7>,
    marker::<8>,
    marker::<9>,
    marker::<10>,
    marker::<11>,
];

/// Forgets a closure's handler when the closure drops.
struct Made {
    made: Registered,
    code: usize,
}

impl Drop for Made {
    fn drop(&mut self) {
        self.made.lock().unwrap().retain(|(c, _)| *c != self.code);
    }
}

// SAFETY: test-only, and short of the contract: a marker is never
// called as code, only through `DirectPrepared::call`, which runs the
// handler on the array a call with the signature would hand it.
unsafe impl Mechanism for Direct {
    fn prepare(&self, _: &CSignature) -> Result<Arc<dyn Prepared>, TableError> {
        Ok(Arc::new(DirectPrepared {
            made: Arc::clone(&self.made),
        }))
    }
}

// SAFETY: as `Direct`.
unsafe impl Prepared for DirectPrepared {
    fn closure(self: Arc<Self>, handler: SlotHandler) -> Result<Closure, TableError> {
        let mut made = self.made.lock().unwrap();
        let free = MARKERS
            .iter()
            .map(|m| *m as usize)
            .find(|m| made.iter().all(|(c, _)| c != m))
            .ok_or_else(|| TableError::Mechanism("out of markers".to_string()))?;
        made.push((free, Arc::new(handler)));
        let code = MARKERS
            .into_iter()
            .find(|m| *m as usize == free)
            .expect("a marker");
        let owner = Made {
            made: Arc::clone(&self.made),
            code: free,
        };
        // SAFETY: as `Direct`: the marker stands for the handler while
        // `owner` keeps it registered.
        Ok(unsafe { Closure::new(code, Box::new(owner)) })
    }

    unsafe fn call(&self, f: unsafe extern "C" fn(), args: &[*mut c_void]) -> u32 {
        let handler = self
            .made
            .lock()
            .unwrap()
            .iter()
            .find(|(c, _)| *c == f as usize)
            .map(|(_, h)| Arc::clone(h))
            .expect("a closure this mechanism made");
        // SAFETY: the caller's contract: the array of a call with the
        // signature the handler's slot has.
        unsafe { handler.call(args.as_ptr()) }
    }
}

type GreetFn = unsafe extern "C" fn(*mut c_void, Str, *mut Map, *mut ProviderError) -> Status;

#[test]
fn a_table_is_built_with_its_header_and_a_null_for_each_slot_left_out() {
    let greeter = kind("greeter");
    let serve: Arc<dyn Serve> = Arc::new(Served::default());
    let table = ServedTable::new(
        Arc::clone(&greeter),
        |s| s.name() != "shout",
        serve,
        &Direct::default(),
    )
    .expect("built");
    // SAFETY: the table's own header.
    let header = unsafe { table.as_ptr().cast::<KindHeader>().read() };
    assert_eq!(header.floor_hash, greeter.floor_hash());
    assert_eq!(header.struct_size as usize, greeter.size());
    // SAFETY: two pointer-sized slots after the header.
    let (greet, shout) = unsafe {
        let slots = table.as_ptr().cast::<u8>().add(8).cast::<Option<GreetFn>>();
        (slots.read(), slots.add(1).read())
    };
    assert!(greet.is_some());
    assert!(shout.is_none());

    let required = ServedTable::new(
        greeter,
        |s| s.name() != "greet",
        Arc::new(Served::default()),
        &Direct::default(),
    );
    assert_eq!(
        required.unwrap_err(),
        TableError::MissingRequired("greet".to_string())
    );
}

#[test]
fn a_signature_is_read_from_the_slot() {
    let greeter = kind("greeter");
    let (greet, _) = greeter.slot("greet").expect("a slot");
    let signature = CSignature::of_slot(&greeter, greet).expect("a signature");
    let view = CType::Struct(vec![CType::Pointer, CType::Usize]);
    assert_eq!(
        signature.args(),
        &[CType::Pointer, view, CType::Pointer, CType::Pointer]
    );
    assert_eq!(signature.returns(), CReturn::Status);
    assert_eq!(CSignature::destroy().returns(), CReturn::Nothing);
    assert_eq!(CSignature::destroy().args(), &[CType::Pointer]);
}

fn call_on(
    caller: &Caller,
    table: &ServedTable,
    n: usize,
    slot: usize,
    args: Vec<Arg<'_>>,
) -> Result<Answer, ProviderError> {
    // SAFETY: a table built for the caller's kind, alive for the call.
    unsafe { caller.call_raw(table.as_ptr(), table.size(), ctx(n), slot, args) }
}

/// A slot its description marks `sensitive` is answered in the wiping
/// allocator, and the same slot unmarked in this side's own.
/// The greeter kind with `greet` and `shout` marked sensitive.
fn marked_greeter() -> Arc<KindDescription> {
    let text = include_str!("../../../../../examples/greeter_kind/include/greeter_kind.kinds.json");
    let mut json: serde_json::Value = serde_json::from_str(text).expect("JSON");
    let greeter = json["kinds"]
        .as_array_mut()
        .expect("kinds")
        .iter_mut()
        .find(|k| k["name"] == "greeter")
        .expect("described");
    for slot in greeter["slots"].as_array_mut().expect("slots") {
        if slot["name"] == "greet" || slot["name"] == "shout" {
            slot["sensitive"] = serde_json::Value::Bool(true);
        }
    }
    Arc::new(KindDescription::from_value(&value_of(greeter)).expect("a description"))
}

/// A table served at run time answers a sensitive slot in the wiping
/// allocator, a text answer included, when its caller named none; its
/// caller keeps a sensitive text answer as a value there, never a
/// `String`.
#[test]
fn a_served_table_answers_a_sensitive_slot_in_the_wiping_allocator() {
    let serve = Served::default();
    for (described, wiping) in [(marked_greeter(), true), (kind("greeter"), false)] {
        let (shout, _) = described.slot("shout").expect("a slot");
        let mut c = ctx(7);
        let mut arg = Str::new("ab");
        let mut out = Text::new("");
        let mut out_p: *mut Text = &mut out;
        let args = array(&mut [&mut c, &mut arg, &mut out_p]);
        // SAFETY: the array of a call to `shout`: ctx, str, out.
        let status = unsafe { dispatch(&serve, &described, shout, args.as_ptr()) };
        assert_eq!(status, Status::GUATIAO_OK);
        assert_eq!(&*out, "AB");
        assert_eq!(out.alloc().expect("owned").is_wiping(), wiping, "text");

        let (greet, _) = described.slot("greet").expect("a slot");
        let mut c = ctx(7);
        let mut arg = Str::new("di");
        // A carrier naming no allocator: the served side chooses.
        let mut out = Map::new();
        out.alloc = core::ptr::null();
        let mut out_p: *mut Map = &mut out;
        let mut err = ProviderError::none();
        let mut err_p: *mut ProviderError = &mut err;
        let args = array(&mut [&mut c, &mut arg, &mut out_p, &mut err_p]);
        // SAFETY: the array of a call to `greet`: ctx, str, out, err.
        let status = unsafe { dispatch(&serve, &described, greet, args.as_ptr()) };
        assert_eq!(status, Status::GUATIAO_OK);
        assert_eq!(out.alloc().expect("owned").is_wiping(), wiping, "map");
    }

    let mechanism = Direct::default();
    let serve = Arc::new(Served::default());
    let marked = marked_greeter();
    let (shout, _) = marked.slot("shout").expect("a slot");
    let table = ServedTable::new(Arc::clone(&marked), |_| true, serve, &mechanism).expect("built");
    let caller = Caller::new(marked, &mechanism).expect("prepared");
    let Ok(Answer::Value(text)) = call_on(&caller, &table, 4, shout, vec![Arg::Str("ab")]) else {
        panic!("a sensitive text answer is a value");
    };
    assert_eq!(TryAsRef::<str>::try_as_ref(&text), Some("AB"));
    assert!(text.alloc().expect("owned").is_wiping());
}

#[test]
fn a_caller_names_the_wiping_allocator_for_a_sensitive_slot() {
    let text = include_str!("../../../../../examples/greeter_kind/include/greeter_kind.kinds.json");
    let mut json: serde_json::Value = serde_json::from_str(text).expect("JSON");
    let greeter = json["kinds"]
        .as_array_mut()
        .expect("kinds")
        .iter_mut()
        .find(|k| k["name"] == "greeter")
        .expect("described");
    for slot in greeter["slots"].as_array_mut().expect("slots") {
        if slot["name"] == "greet" {
            slot["sensitive"] = serde_json::Value::Bool(true);
        }
    }
    let marked = Arc::new(KindDescription::from_value(&value_of(greeter)).expect("a description"));
    let (greet, slot) = marked.slot("greet").expect("a slot");
    assert!(slot.sensitive());
    assert_eq!(marked.floor_hash(), kind("greeter").floor_hash());

    let mechanism = Direct::default();
    let serve = Arc::new(Served::default());
    for (described, wiping) in [(marked, true), (kind("greeter"), false)] {
        let table = ServedTable::new(Arc::clone(&described), |_| true, serve.clone(), &mechanism)
            .expect("built");
        let caller = Caller::new(described, &mechanism).expect("prepared");
        let Ok(Answer::Map(map)) = call_on(&caller, &table, 4, greet, vec![Arg::Str("di")]) else {
            panic!("a map");
        };
        assert_eq!(map.alloc().expect("owned").is_wiping(), wiping);
    }
}

#[test]
fn a_caller_reaches_a_served_table_with_every_shape() {
    let mechanism = Direct::default();
    let serve = Arc::new(Served::default());
    let wide = kind("wide");
    let table =
        ServedTable::new(Arc::clone(&wide), |_| true, serve.clone(), &mechanism).expect("built");
    let caller = Caller::new(Arc::clone(&wide), &mechanism).expect("prepared");
    let call = |slot, args| call_on(&caller, &table, 2, slot, args);
    assert!(matches!(
        call(0, vec![Arg::Int(i64::MIN)]),
        Ok(Answer::Int(i64::MIN))
    ));
    assert!(matches!(
        call(1, vec![Arg::Uint(u64::MAX)]),
        Ok(Answer::Uint(u64::MAX))
    ));
    assert_eq!(
        call(0, vec![Arg::Uint(u64::MAX)]).unwrap_err().status,
        Status::GUATIAO_ERR_BAD_VALUE,
        "narrowed, and refused"
    );

    let greeter = kind("greeter");
    let table =
        ServedTable::new(Arc::clone(&greeter), |_| true, serve.clone(), &mechanism).expect("built");
    let caller = Caller::new(Arc::clone(&greeter), &mechanism).expect("prepared");
    let call = |slot, args: Vec<Arg<'static>>| call_on(&caller, &table, 4, slot, args);
    let (greet, _) = greeter.slot("greet").expect("a slot");
    let Ok(Answer::Map(map)) = call(greet, vec![Arg::Str("di")]) else {
        panic!("a map");
    };
    assert_eq!(
        map.get("greeting").and_then(TryAsRef::<str>::try_as_ref),
        Some("hello, di (4)")
    );
    let refused = call(greet, vec![Arg::Str("")]).unwrap_err();
    assert_eq!(refused.message(), "nobody to greet");
    let (check, _) = greeter.slot("check").expect("a slot");
    let mut config = Map::new();
    assert!(matches!(
        call_on(&caller, &table, 4, check, vec![Arg::LentMap(&mut config)]),
        Ok(Answer::Bool(true))
    ));
    assert_eq!(
        config.get("name").and_then(TryAsRef::<str>::try_as_ref),
        Some("ana")
    );
    let (shout, _) = greeter.slot("shout").expect("a slot");
    assert!(matches!(call(shout, vec![Arg::Str("ab")]), Ok(Answer::Text(t)) if t == "AB"));
    let (from, _) = greeter.slot("greet_from").expect("a slot");
    let mut given = Map::new();
    given.set("name", "ed");
    assert!(matches!(
        call(from, vec![Arg::TakenMap(given)]),
        Ok(Answer::Map(_))
    ));
}

#[test]
fn an_object_table_built_at_run_time_is_destroyed_through_its_handler() {
    let mechanism = Direct::default();
    let serve = Arc::new(Served::default());
    let listener = kind("listener");
    let table = ServedTable::new(Arc::clone(&listener), |_| true, serve.clone(), &mechanism)
        .expect("built");
    let caller = Caller::new(listener, &mechanism).expect("prepared");
    let mut object = table.object(11).expect("an object kind");
    assert!(matches!(
        object.call(&caller, 0, vec![Arg::Str("hi")]),
        Ok(Answer::Nothing)
    ));
    // `destroy` is a marker here, never called as code: give the object
    // up and run the handler as its closure would.
    let raw = object.into_raw();
    let mut c = raw.ctx;
    let args = array(&mut [&mut c]);
    let destroy = mechanism.made.lock().unwrap()[0].1.clone();
    // SAFETY: `destroy(ctx)`: the array of a call with one pointer.
    assert_eq!(unsafe { destroy.call(args.as_ptr()) }, 0);
    assert_eq!(*serve.destroyed.lock().unwrap(), 1);
}

#[test]
fn a_lent_object_is_called_from_another_thread_while_lent_and_refused_after() {
    let mechanism = Direct::default();
    let serve = Arc::new(Served::default());
    let listener = kind("listener");
    let table = ServedTable::new(Arc::clone(&listener), |_| true, serve.clone(), &mechanism)
        .expect("built");
    let caller = Arc::new(Caller::new(listener, &mechanism).expect("prepared"));
    let object = table.object(12).expect("an object kind");
    // SAFETY: an object this test owns, lent for the scope below.
    let lent = unsafe { LentObject::from_raw(object.as_raw()) };
    let kept = lent.share(|handle| {
        let (h, c) = (handle.clone(), Arc::clone(&caller));
        let answered = std::thread::spawn(move || h.call(&c, 0, vec![Arg::Str("hi")]))
            .join()
            .expect("the thread ran");
        assert!(matches!(answered, Ok(Answer::Nothing)));
        handle
    });
    let after = kept.call(&caller, 0, vec![Arg::Str("late")]).unwrap_err();
    assert_eq!(after.status, Status::GUATIAO_ERR_GONE);
    assert_eq!(
        *serve.calls.lock().unwrap(),
        1,
        "the late call never reached it"
    );
    // Its `destroy` is a marker: let it go without calling it.
    let _ = object.into_raw();
}

// --- a provider's own slots ----------------------------------------------------

/// Builds instances numbered from 100, remembering each provider's
/// configuration, and answers `available` from `down`.
#[derive(Default)]
struct Instances {
    built: Mutex<Vec<(usize, usize, Value)>>,
    gone: Mutex<Vec<(usize, usize)>>,
    down: Mutex<Option<String>>,
}

impl Serve for Instances {
    fn call(
        &self,
        _: usize,
        _: &KindDescription,
        _: usize,
        _: Vec<Arg<'_>>,
    ) -> Result<Answer, ProviderError> {
        Ok(Answer::Nothing)
    }

    fn create(&self, provider: usize, config: &Value) -> Result<usize, ProviderError> {
        if TryAsRef::<Map>::try_as_ref(config).is_some_and(|m| m.get("refuse").is_some()) {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_BAD_VALUE,
                "refused, as asked",
            ));
        }
        if TryAsRef::<Map>::try_as_ref(config).is_some_and(|m| m.get("zero").is_some()) {
            return Ok(0);
        }
        let mut built = self.built.lock().unwrap();
        let instance = 100 + built.len();
        built.push((provider, instance, config.clone()));
        Ok(instance)
    }

    fn destroy_instance(&self, provider: usize, instance: usize) {
        self.gone.lock().unwrap().push((provider, instance));
    }

    fn available(&self, _provider: usize) -> Result<(), String> {
        match self.down.lock().unwrap().clone() {
            Some(why) if why == "panic" => panic!("asked to"),
            Some(why) => Err(why),
            None => Ok(()),
        }
    }
}

/// Runs the closure at `code` that `mechanism` made, on `args`, as a call
/// through it would.
fn run(mechanism: &Direct, code: usize, args: &[*mut c_void]) -> u32 {
    let handler = mechanism
        .made
        .lock()
        .unwrap()
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, h)| Arc::clone(h))
        .expect("a closure the mechanism made");
    // SAFETY: the array of a call with the slot's signature.
    unsafe { handler.call(args.as_ptr()) }
}

fn create_through(
    mechanism: &Direct,
    slots: &ServedProvider,
    config: Option<&Value>,
) -> (u32, *mut c_void, ProviderError) {
    let code = slots.create_slot().expect("a create slot") as usize;
    let mut c = core::ptr::null_mut::<c_void>();
    let mut config_p: *const Value = config.map_or(core::ptr::null(), |c| c);
    let mut out = core::ptr::null_mut::<c_void>();
    let mut out_p: *mut *mut c_void = &mut out;
    let mut err = ProviderError::none();
    let mut err_p: *mut ProviderError = &mut err;
    let args = array(&mut [&mut c, &mut config_p, &mut out_p, &mut err_p]);
    let status = run(mechanism, code, &args);
    (status, out, err)
}

#[test]
fn a_served_provider_builds_and_destroys_instances_through_its_handler() {
    let mechanism = Direct::default();
    let serve = Arc::new(Instances::default());
    let slots = ServedProvider::new(7, true, false, serve.clone(), &mechanism).expect("built");
    assert!(slots.available_slot().is_none());

    let mut config = Map::new();
    config.set("word", "hi");
    let config = Value::from(config);
    let (status, out, _) = create_through(&mechanism, &slots, Some(&config));
    assert_eq!(status, u32::from(Status::GUATIAO_OK));
    assert_eq!(out.addr(), 100);
    assert_eq!(serve.built.lock().unwrap()[0], (7, 100, config));

    // Refused in the provider's words; no configuration at all; an
    // instance of 0, which would read as none.
    let mut refuse = Map::new();
    refuse.set("refuse", true);
    let (status, out, err) = create_through(&mechanism, &slots, Some(&Value::from(refuse)));
    assert_eq!(status, u32::from(Status::GUATIAO_ERR_BAD_VALUE));
    assert!(out.is_null());
    assert_eq!(err.message(), "refused, as asked");
    let (status, _, err) = create_through(&mechanism, &slots, None);
    assert_eq!(status, u32::from(Status::GUATIAO_ERR_NULL));
    assert_eq!(err.message(), "no configuration");
    let mut zero = Map::new();
    zero.set("zero", true);
    let (status, out, _) = create_through(&mechanism, &slots, Some(&Value::from(zero)));
    assert_eq!(status, u32::from(Status::GUATIAO_ERR_INTERNAL));
    assert!(out.is_null());

    let destroy = slots.destroy_slot().expect("a destroy slot") as usize;
    let mut c = core::ptr::null_mut::<c_void>();
    let mut instance = ctx(100);
    let args = array(&mut [&mut c, &mut instance]);
    assert_eq!(run(&mechanism, destroy, &args), 0);
    assert_eq!(*serve.gone.lock().unwrap(), [(7, 100)]);
}

#[test]
fn a_served_provider_answers_available_and_keeps_every_reason_it_gave() {
    let mechanism = Direct::default();
    let serve = Arc::new(Instances::default());
    let slots = ServedProvider::new(3, false, true, serve.clone(), &mechanism).expect("built");
    assert!(slots.create_slot().is_none() && slots.destroy_slot().is_none());
    let code = slots.available_slot().expect("an available slot") as usize;
    let ask = || {
        let mut c = core::ptr::null_mut::<c_void>();
        let mut reason = Str::empty();
        let mut reason_p: *mut Str = &mut reason;
        let args = array(&mut [&mut c, &mut reason_p]);
        let answer = run(&mechanism, code, &args);
        (answer, reason)
    };

    let (answer, reason) = ask();
    assert_eq!((answer, <&[u8]>::from(reason)), (1, &b""[..]));

    *serve.down.lock().unwrap() = Some("no device".to_string());
    let (answer, first) = ask();
    assert_eq!(answer, 0);
    // Many other reasons later, the first one's words are still there.
    for i in 0..40 {
        *serve.down.lock().unwrap() = Some(format!("reason {i}"));
        assert_eq!(ask().0, 0);
    }
    assert_eq!(<&[u8]>::from(first), b"no device");
    *serve.down.lock().unwrap() = Some("no device".to_string());
    let (_, again) = ask();
    assert_eq!(<&[u8]>::from(again).as_ptr(), <&[u8]>::from(first).as_ptr());
}

/// Leaks the panic's payload by design, so Miri runs it with leaks
/// ignored (its name is what the Miri command skips otherwise).
#[test]
fn a_panic_or_no_place_for_the_reason_still_answers_unavailable() {
    let mechanism = Direct::default();
    let serve = Arc::new(Instances::default());
    let slots = ServedProvider::new(3, false, true, serve.clone(), &mechanism).expect("built");
    let code = slots.available_slot().expect("an available slot") as usize;

    *serve.down.lock().unwrap() = Some("no device".to_string());
    let mut c = core::ptr::null_mut::<c_void>();
    let mut nowhere = core::ptr::null_mut::<Str>();
    let args = array(&mut [&mut c, &mut nowhere]);
    assert_eq!(run(&mechanism, code, &args), 0);

    // A panic is an answer too: unavailable, and saying so.
    *serve.down.lock().unwrap() = Some("panic".to_string());
    let mut reason = Str::empty();
    let mut reason_p: *mut Str = &mut reason;
    let args = array(&mut [&mut c, &mut reason_p]);
    assert_eq!(run(&mechanism, code, &args), 0);
    assert_eq!(
        <&[u8]>::from(reason),
        b"the provider's `available` panicked"
    );
}

#[test]
fn a_provider_slots_signature_is_fixed() {
    assert_eq!(CSignature::create().args(), vec![CType::Pointer; 4]);
    assert_eq!(CSignature::create().returns(), CReturn::Status);
    assert_eq!(
        CSignature::destroy_instance().args(),
        vec![CType::Pointer; 2]
    );
    assert_eq!(CSignature::destroy_instance().returns(), CReturn::Nothing);
    assert_eq!(CSignature::available().args(), vec![CType::Pointer; 2]);
    assert_eq!(CSignature::available().returns(), CReturn::Bool);
}

/// Reasons asked for from several threads at once, each view still read
/// after the others have grown the store, and new ones past the bound
/// answered with the fixed sentence.
#[test]
fn reasons_from_many_threads_stay_readable_and_are_bounded() {
    let reasons = Arc::new(Reasons::default());
    let per = if cfg!(miri) { 3 } else { 20 };
    let workers: Vec<_> = (0..4)
        .map(|t| {
            let reasons = Arc::clone(&reasons);
            std::thread::spawn(move || {
                let mut views = Vec::new();
                for i in 0..per {
                    let why = format!("thread {t} reason {i}");
                    views.push((why.clone(), reasons.keep(why)));
                }
                // Every view this thread was handed, after the others grew
                // the store behind it.
                for (why, view) in &views {
                    let read = <&[u8]>::from(*view);
                    assert!(read == why.as_bytes() || read == TOO_MANY_REASONS.as_bytes());
                }
            })
        })
        .collect();
    for w in workers {
        w.join().expect("the thread ran");
    }
    if !cfg!(miri) {
        // 80 asked, 64 kept: the rest read as the fixed sentence.
        assert_eq!(reasons.0.lock().unwrap().len(), REASONS);
        let past = reasons.keep("one more".to_string());
        assert_eq!(<&[u8]>::from(past), TOO_MANY_REASONS.as_bytes());
        assert_eq!(reasons.0.lock().unwrap().len(), REASONS);
    }
}

// --- an instance built for a kind bound at run time ---------------------------

/// What the test provider's `create` built and `destroy` released: the
/// provider's `ctx` points at it.
#[derive(Default)]
struct Record {
    built: Mutex<usize>,
    released: Mutex<Vec<usize>>,
}

/// Builds instance 7 from a map, or refuses one holding `refuse`.
unsafe extern "C" fn test_create(
    provider: *mut c_void,
    config: *const Value,
    out: *mut *mut c_void,
    err: *mut ProviderError,
) -> Status {
    // SAFETY: the caller hands a live value and writable out-slots.
    let config = unsafe { &*config };
    if TryAsRef::<Map>::try_as_ref(config).is_some_and(|m| m.get("refuse").is_some()) {
        // SAFETY: as above.
        unsafe {
            err.write(ProviderError::new(
                Status::GUATIAO_ERR_BAD_VALUE,
                "refused, as asked",
            ))
        };
        return Status::GUATIAO_ERR_BAD_VALUE;
    }
    // SAFETY: the provider's ctx is the test's `Record`, alive for the test.
    let record = unsafe { &*provider.cast::<Record>() };
    *record.built.lock().unwrap() += 1;
    // SAFETY: as above.
    unsafe { out.write(ctx(7)) };
    Status::GUATIAO_OK
}

unsafe extern "C" fn test_destroy(provider: *mut c_void, instance: *mut c_void) {
    // SAFETY: as in `test_create`.
    let record = unsafe { &*provider.cast::<Record>() };
    record.released.lock().unwrap().push(instance.addr());
}

#[test]
fn a_described_remote_over_an_instance_calls_it_and_destroys_it_once() {
    let record = Record::default();
    let built = || *record.built.lock().unwrap();
    let released = || record.released.lock().unwrap().clone();
    let mechanism = Direct::default();
    let serve = Arc::new(Served::default());
    let greeter = kind("greeter");
    let table =
        ServedTable::new(Arc::clone(&greeter), |_| true, serve.clone(), &mechanism).expect("built");
    let schema = value_of(&serde_json::json!({
        "type": "object",
        "properties": {"word": {"type": "string"}, "refuse": {"type": "boolean"}},
        "additionalProperties": false
    }));
    let view = ProviderView {
        kinds: vec!["greeter".to_string()],
        id: "built".to_string(),
        display_name: String::new(),
        config: Some(schema),
        vtable: core::ptr::null(),
        vtable_size: 0,
        ctx: (&raw const record).cast_mut().cast(),
        meta: None,
        version: None,
        available: None,
        create: Some(test_create),
        destroy: Some(test_destroy),
        kind_descriptions: None,
        hold: Hold::None,
        tables: vec![("greeter".to_string(), table.as_ptr(), table.size())],
        not_code: Vec::new(),
    };
    let caller = || Arc::new(Caller::new(Arc::clone(&greeter), &mechanism).expect("prepared"));
    let config = |key: &str, value: Value| {
        let mut map = Map::new();
        map.set(key, value);
        Value::from(map)
    };

    let remote = DescribedRemote::instantiate(&view, caller(), &config("word", Value::from("hi")))
        .expect("built");
    let Ok(Answer::Map(map)) = remote.call_named("greet", vec![Arg::Str("di")]) else {
        panic!("a map");
    };
    assert_eq!(
        map.get("greeting").and_then(TryAsRef::<str>::try_as_ref),
        Some("hello, di (7)"),
        "called with the instance as its ctx"
    );
    assert_eq!(built(), 1);
    assert!(released().is_empty());
    drop(remote);
    assert_eq!(released(), [7], "destroyed once");

    // Refused by the provider, and by the schema before it is asked:
    // nothing built, nothing destroyed.
    match DescribedRemote::instantiate(&view, caller(), &config("refuse", Value::from(true))) {
        Err(InstantiateError::Refused(e)) => assert_eq!(e.message(), "refused, as asked"),
        other => panic!("refused: {other:?}"),
    }
    assert!(matches!(
        DescribedRemote::instantiate(&view, caller(), &config("wrod", Value::from("x"))),
        Err(InstantiateError::Invalid(_))
    ));

    // A view with no table of the kind builds nothing.
    let other = ProviderView {
        tables: Vec::new(),
        not_code: Vec::new(),
        ..view.clone()
    };
    match DescribedRemote::instantiate(&other, caller(), &config("word", Value::from("hi"))) {
        Err(InstantiateError::Refused(e)) => assert_eq!(e.status, Status::GUATIAO_ERR_WRONG_KIND),
        other => panic!("refused: {other:?}"),
    }
    assert_eq!(built(), 1);
    assert_eq!(released(), [7]);
}

/// Sums a borrowed list of integers, which it can read and not change.
struct Summer;

impl Serve for Summer {
    fn call(
        &self,
        _ctx: usize,
        _kind: &KindDescription,
        _slot: usize,
        args: Vec<Arg<'_>>,
    ) -> Result<Answer, ProviderError> {
        let [Arg::List(items)] = args.as_slice() else {
            panic!("{args:?}");
        };
        let sum = items.iter().filter_map(|v| i64::try_from(v).ok()).sum();
        Ok(Answer::Int(sum))
    }

    fn destroy(&self, _ctx: usize) {}
}

fn summer() -> Arc<KindDescription> {
    let json = serde_json::json!({
        "name": "summer", "floor_hash": 1, "object": false,
        "slots": [{"name": "sum", "required": true, "fallible": false,
            "args": [{"name": "items", "type": "list", "pass": "borrowed"}],
            "answer": {"type": "i64"}}]
    });
    Arc::new(KindDescription::from_value(&value_of(&json)).expect("a description"))
}

#[test]
fn a_borrowed_list_is_read_by_the_slot_and_stays_the_callers() {
    let summer = summer();
    let mut items = List::new();
    for n in [1i64, 2, 39] {
        items.push(Value::from(n));
    }

    let mut c = ctx(1);
    let mut items_p: *const List = &items;
    let mut out = 0i64;
    let mut out_p: *mut i64 = &mut out;
    let args = array(&mut [&mut c, &mut items_p, &mut out_p]);
    // SAFETY: the array of a call to `sum`: ctx, list, out.
    let status = unsafe { dispatch(&Summer, &summer, 0, args.as_ptr()) };
    assert_eq!(status, Status::GUATIAO_OK);
    assert_eq!(out, 42);

    let mut null: *const List = core::ptr::null();
    let args = array(&mut [&mut c, &mut null, &mut out_p]);
    // SAFETY: as above, with a null list.
    let status = unsafe { dispatch(&Summer, &summer, 0, args.as_ptr()) };
    assert_eq!(status, Status::GUATIAO_ERR_NULL);

    let mechanism = Direct::default();
    let table = ServedTable::new(Arc::clone(&summer), |_| true, Arc::new(Summer), &mechanism)
        .expect("built");
    let caller = Caller::new(summer, &mechanism).expect("prepared");
    assert!(matches!(
        call_on(&caller, &table, 1, 0, vec![Arg::List(&items)]),
        Ok(Answer::Int(42))
    ));
    assert_eq!(items.len(), 3, "the caller's list, as it was");
}

/// A sensitive slot's refusal keeps its message in the wiping allocator
/// and prints `[sensitive]` in its place; the same refusal from an
/// unmarked slot is plain.
#[test]
fn a_sensitive_slots_error_is_wiped_and_not_printed() {
    let mechanism = Direct::default();
    let serve = Arc::new(Served::default());
    for (described, sensitive) in [(marked_greeter(), true), (kind("greeter"), false)] {
        let (greet, _) = described.slot("greet").expect("a slot");
        let table = ServedTable::new(Arc::clone(&described), |_| true, serve.clone(), &mechanism)
            .expect("built");
        let caller = Caller::new(described, &mechanism).expect("prepared");
        let Err(e) = call_on(&caller, &table, 4, greet, vec![Arg::Str("")]) else {
            panic!("an empty name is refused");
        };
        assert_eq!(e.status, Status::GUATIAO_ERR_BAD_VALUE);
        assert_eq!(e.message(), "nobody to greet");
        assert_eq!(e.message.alloc().expect("owned").is_wiping(), sensitive);
        let shown = [format!("{e:?}"), e.to_string()];
        for text in &shown {
            assert_eq!(text.contains("nobody to greet"), !sensitive, "{text}");
            assert_eq!(text.contains("[sensitive]"), sensitive, "{text}");
        }
    }
}

/// A document holding `run`, which lends records, `converter`, which
/// opens a `run`, `relay`, which opens a `converter`, and the greeter,
/// which opens neither.
fn records_document() -> Vec<KindDescription> {
    let text = r#"{"kinds": [
        {"name": "converter", "floor_hash": 1, "object": false, "slots": [
            {"name": "open", "required": true, "fallible": true, "args": [],
             "answer": {"type": "object", "kind": "run"}}]},
        {"name": "relay", "floor_hash": 1, "object": false, "slots": [
            {"name": "pass", "required": true, "fallible": true,
             "args": [{"name": "c", "type": "object", "kind": "converter", "pass": "lent"}]}]},
        {"name": "run", "floor_hash": 4180370995, "object": true, "slots": [
            {"name": "pull", "required": true, "fallible": true,
             "args": [{"name": "output", "type": "u32"},
                      {"name": "units", "type": "records", "record": "Unit", "layout": 2401305515}],
             "answer": {"type": "u64"}}]},
        {"name": "plain", "floor_hash": 1, "object": false, "slots": [
            {"name": "count", "required": true, "fallible": false, "args": [],
             "answer": {"type": "u32"}}]}]}"#;
    KindDescription::document_json(text).expect("a document every reader takes")
}

#[test]
fn a_kind_lending_records_and_one_opening_it_are_refused_by_name() {
    let kinds = records_document();
    let by_name = |name: &str| {
        Arc::new(
            kinds
                .iter()
                .find(|k| k.name() == name)
                .expect("read")
                .clone(),
        )
    };
    let run = "slot `pull` takes records (`Unit`), which only Rust and C carry";
    assert_eq!(by_name("run").only_rust_and_c(), Some(run));
    assert_eq!(
        by_name("converter").only_rust_and_c(),
        Some(format!("`converter` opens a `run`: {run}").as_str())
    );
    assert_eq!(
        by_name("relay").only_rust_and_c(),
        Some(format!("`relay` opens a `converter`: `converter` opens a `run`: {run}").as_str())
    );
    assert_eq!(by_name("plain").only_rust_and_c(), None);

    for name in ["run", "converter", "relay"] {
        let refused =
            Caller::new(by_name(name), &Direct::default()).expect_err("only Rust and C carry it");
        let text = refused.to_string();
        assert!(text.contains(run), "{name}: {text}");
        assert!(text.contains(&format!("the kind `{name}`")), "{text}");
        let refused = ServedTable::new(
            by_name(name),
            |_| true,
            Arc::new(Served::default()),
            &Direct::default(),
        )
        .expect_err("only Rust and C carry it");
        assert!(
            matches!(refused, TableError::OnlyRustAndC { .. }),
            "{refused}"
        );
    }
    Caller::new(by_name("plain"), &Direct::default()).expect("the other kinds are not refused");
    // The kind read alone still refuses its records.
    let alone =
        KindDescription::from_value(&by_name("run").to_value().expect("a value")).expect("read");
    assert!(CSignature::of_slot(&alone, 0).is_err());
    assert!(Caller::new(Arc::new(alone), &Direct::default()).is_err());
}

#[test]
fn records_are_read_and_written_back_as_described() {
    let run = records_document()
        .into_iter()
        .find(|k| k.name() == "run")
        .expect("read");
    let arg = &run.slots()[0].args()[1];
    assert_eq!(
        arg.ty(),
        &ArgType::Records {
            record: "Unit".to_string(),
            layout: 2_401_305_515
        }
    );
    let again = KindDescription::from_value(&run.to_value().expect("a value")).expect("read");
    assert_eq!(again, run);
    assert_eq!(
        KindDescription::floor_hash_json(
            &crate::json::write(&run.to_value().unwrap()).expect("JSON")
        )
        .expect("hashed"),
        4_180_370_995
    );
}

/// Answers each slot of a kind with no arguments by its number plus one.
struct Numbered;

impl Serve for Numbered {
    fn call(
        &self,
        _ctx: usize,
        _kind: &KindDescription,
        slot: usize,
        _args: Vec<Arg<'_>>,
    ) -> Result<Answer, ProviderError> {
        Ok(Answer::Int(slot as i64 + 1))
    }
}

/// The kind `counter` as each generation of it describes it: `base` it
/// was born with, `more` added in generation 1.
fn counter(generation: u32) -> Arc<KindDescription> {
    let base = serde_json::json!({"name": "base", "required": true, "fallible": false,
        "args": [], "answer": {"type": "i64"}});
    let more = serde_json::json!({"name": "more", "required": false, "fallible": false,
        "since": 1, "args": [], "answer": {"type": "i64"}});
    let json = if generation == 0 {
        serde_json::json!({"name": "counter", "floor_hash": 5, "object": false,
            "slots": [base]})
    } else {
        serde_json::json!({"name": "counter", "floor_hash": 5, "generations": [77],
            "object": false, "slots": [base, more]})
    };
    Arc::new(KindDescription::from_value(&value_of(&json)).expect("a description"))
}

/// A table's words, copied to be changed; the closures stay `served`'s.
fn words_of(served: &ServedTable) -> Vec<*const c_void> {
    let words = served.size() / size_of::<usize>();
    // SAFETY: the served table's own `size` bytes, pointer-aligned.
    unsafe { core::slice::from_raw_parts(served.as_ptr().cast::<*const c_void>(), words) }.to_vec()
}

fn call_words(
    caller: &Caller,
    words: &[*const c_void],
    size: usize,
    slot: usize,
) -> Result<Answer, ProviderError> {
    assert!(size <= size_of_val(words));
    // SAFETY: `size` bytes of `words`, at most its length, alive for the call.
    unsafe { caller.call_raw(words.as_ptr().cast(), size, ctx(1), slot, Vec::new()) }
}

fn int(answer: Result<Answer, ProviderError>) -> i64 {
    match answer {
        Ok(Answer::Int(n)) => n,
        other => panic!("an int: {other:?}"),
    }
}

fn refused(answer: Result<Answer, ProviderError>, status: Status) -> String {
    match answer {
        Err(e) => {
            assert_eq!(e.status, status, "{}", e.message());
            e.message().to_string()
        }
        Ok(other) => panic!("refused: {other:?}"),
    }
}

#[test]
fn a_table_of_a_kind_that_grew_holds_each_generations_hash_before_its_slots() {
    let mechanism = Direct::default();
    let grown = counter(1);
    let table = ServedTable::new(Arc::clone(&grown), |_| true, Arc::new(Numbered), &mechanism)
        .expect("built");
    let w = size_of::<usize>();
    assert_eq!(table.size(), 8 + 3 * w);
    assert_eq!(grown.floor(), 8 + w);
    let words = words_of(&table);
    let header = HEADER_WORDS;
    assert!(!words[header].is_null(), "base");
    assert_eq!(words[header + 1] as usize, 77, "generation 1's word");
    assert!(!words[header + 2].is_null(), "more");

    let caller = Caller::new(Arc::clone(&grown), &mechanism).expect("prepared");
    assert_eq!(int(call_on(&caller, &table, 1, 0, Vec::new())), 1);
    assert_eq!(int(call_on(&caller, &table, 1, 1, Vec::new())), 2);

    // A caller from before the kind grew reads what it knows of the table.
    let older = Caller::new(counter(0), &mechanism).expect("prepared");
    assert_eq!(int(call_on(&older, &table, 1, 0, Vec::new())), 1);
}

#[test]
fn a_caller_finds_a_slot_of_a_generation_the_table_was_built_before_absent() {
    let mechanism = Direct::default();
    let born =
        ServedTable::new(counter(0), |_| true, Arc::new(Numbered), &mechanism).expect("built");
    let caller = Caller::new(counter(1), &mechanism).expect("prepared");
    assert_eq!(int(call_on(&caller, &born, 1, 0, Vec::new())), 1);
    assert_eq!(
        refused(
            call_on(&caller, &born, 1, 1, Vec::new()),
            Status::GUATIAO_ERR_UNSUPPORTED
        ),
        "the table ends before `more`, of generation 1: it was built before the kind grew it"
    );
}

#[test]
fn a_generation_word_that_is_not_the_kinds_is_refused_and_zero_is_not_offered() {
    let mechanism = Direct::default();
    let grown = counter(1);
    let table = ServedTable::new(Arc::clone(&grown), |_| true, Arc::new(Numbered), &mechanism)
        .expect("built");
    let caller = Caller::new(grown, &mechanism).expect("prepared");
    let size = table.size();
    let at = HEADER_WORDS + 1;

    let mut other = words_of(&table);
    other[at] = core::ptr::without_provenance(78);
    let why = refused(
        call_words(&caller, &other, size, 0),
        Status::GUATIAO_ERR_WRONG_KIND,
    );
    assert!(why.contains("generation 1 of `counter`"), "{why}");

    // Word 0 and its slot filled: the table says nothing of the generation.
    let mut unstated = words_of(&table);
    unstated[at] = core::ptr::null();
    let why = refused(
        call_words(&caller, &unstated, size, 0),
        Status::GUATIAO_ERR_WRONG_KIND,
    );
    assert!(why.contains("its hash word is 0"), "{why}");

    // Word 0 and every slot of it null: the generation is not offered.
    unstated[at + 1] = core::ptr::null();
    assert_eq!(int(call_words(&caller, &unstated, size, 0)), 1);
    refused(
        call_words(&caller, &unstated, size, 1),
        Status::GUATIAO_ERR_UNSUPPORTED,
    );

    // A size where no generation ends.
    let words = words_of(&table);
    let w = size_of::<usize>();
    let why = refused(
        call_words(&caller, &words, 8 + 2 * w, 0),
        Status::GUATIAO_ERR_WRONG_KIND,
    );
    assert!(
        why.contains("where no generation of the kind ends"),
        "{why}"
    );
}

#[test]
fn a_described_remote_counts_the_generations_its_table_declares() {
    let mechanism = Direct::default();
    let view = |table: &ServedTable| ProviderView {
        kinds: vec!["counter".to_string()],
        id: "counted".to_string(),
        display_name: String::new(),
        config: None,
        vtable: core::ptr::null(),
        vtable_size: 0,
        ctx: core::ptr::null_mut(),
        meta: None,
        version: None,
        available: None,
        create: None,
        destroy: None,
        kind_descriptions: None,
        hold: Hold::None,
        tables: vec![("counter".to_string(), table.as_ptr(), table.size())],
        not_code: Vec::new(),
    };
    let caller = || Arc::new(Caller::new(counter(1), &mechanism).expect("prepared"));
    let grown =
        ServedTable::new(counter(1), |_| true, Arc::new(Numbered), &mechanism).expect("built");
    let born =
        ServedTable::new(counter(0), |_| true, Arc::new(Numbered), &mechanism).expect("built");

    let remote = DescribedRemote::new(&view(&grown), caller()).expect("taken");
    assert_eq!(remote.generations(), 2);
    assert!(remote.implements(1));
    let remote = DescribedRemote::new(&view(&born), caller()).expect("taken");
    assert_eq!(remote.generations(), 1);
    assert!(remote.implements(0));
    assert!(
        !remote.implements(1),
        "a generation the table was built before"
    );

    // An older reader of a newer table counts its own generations only.
    let older = Arc::new(Caller::new(counter(0), &mechanism).expect("prepared"));
    let remote = DescribedRemote::new(&view(&grown), older).expect("taken");
    assert_eq!(remote.generations(), 1);
}

/// The kind `tray`, an object kind, as each generation of it describes
/// it: `base` it was born with, `more` added in generation 1.
fn tray(generation: u32) -> Arc<KindDescription> {
    let base = serde_json::json!({"name": "base", "required": true, "fallible": false,
        "args": [], "answer": {"type": "i64"}});
    let more = serde_json::json!({"name": "more", "required": false, "fallible": false,
        "since": 1, "args": [], "answer": {"type": "i64"}});
    let json = if generation == 0 {
        serde_json::json!({"name": "tray", "floor_hash": 6, "object": true,
            "slots": [base]})
    } else {
        serde_json::json!({"name": "tray", "floor_hash": 6, "generations": [77],
            "object": true, "slots": [base, more]})
    };
    Arc::new(KindDescription::from_value(&value_of(&json)).expect("a description"))
}

#[test]
fn an_object_counts_the_generations_its_table_declares() {
    let mechanism = Direct::default();
    let caller = Caller::new(tray(1), &mechanism).expect("prepared");
    let older = Caller::new(tray(0), &mechanism).expect("prepared");
    for (generation, want) in [(0, 1), (1, 2)] {
        let table = ServedTable::new(tray(generation), |_| true, Arc::new(Numbered), &mechanism)
            .expect("built");
        let object = table.object(1).expect("an object kind");
        assert_eq!(object.generations(&caller).expect("counted"), want);
        assert_eq!(object.lend().generations(&caller).expect("counted"), want);
        assert_eq!(object.generations(&older).expect("counted"), 1);
        // `destroy` is a marker here, never called as code.
        let _ = object.into_raw();
    }

    // Another generation 1 is refused, as a call refuses it.
    let table = ServedTable::new(tray(1), |_| true, Arc::new(Numbered), &mechanism).expect("built");
    let mut words = words_of(&table);
    words[HEADER_WORDS + 2] = core::ptr::without_provenance(78);
    let raw = ObjectRaw {
        table: words.as_ptr().cast(),
        size: table.size(),
        ctx: ctx(1),
    };
    // SAFETY: the table's words, alive for the test; never destroyed.
    let object = unsafe { RawObject::from_raw(raw) };
    let why = object.generations(&caller).expect_err("refused");
    assert_eq!(why.status, Status::GUATIAO_ERR_WRONG_KIND);
    assert!(why.message().contains("generation 1 of `tray`"), "{why:?}");
    let _ = object.into_raw();
}
