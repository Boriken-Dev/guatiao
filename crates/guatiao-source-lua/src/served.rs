// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A Lua table of an object kind's methods, served as an object of that
//! kind: what Lua code hands a slot that takes a listener.
//!
//! The object is called on the thread that runs its Lua state, or, while
//! that thread is inside a call to a provider, on a thread the provider
//! calls it from (see [`crate::baton`]). A call made when the state's
//! thread is in no call is refused `GUATIAO_ERR_BUSY`: nothing would run
//! the state until its thread comes back, which may be never.

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use guatiao::library::ProviderError;
use guatiao::library::kind::{
    Answer, Arg, KindDescription, LentHandle, LentObject, RawObject, Serve, ServedTable,
};
use guatiao::{List, Map, Status, Value};
use guatiao_bridge::Held;
use guatiao_libffi::Libffi;
use mlua::prelude::*;

use crate::baton::{Baton, OnBaton, Outgoing};
use crate::calls::{self, Handle, Outcome, ReadBack, Received};

/// What one Lua state serves: its objects, by the number each was served
/// under, and who may run the state to call them.
pub(crate) struct Shared {
    baton: Arc<Baton>,
    objects: Mutex<BTreeMap<usize, OnBaton<(mlua::WeakLua, LuaTable)>>>,
    /// Objects let go from a thread that could not run the state to drop
    /// them: the next thread that runs it does.
    doomed: Mutex<Vec<usize>>,
    next: AtomicUsize,
}

impl Shared {
    fn new() -> Shared {
        Shared {
            baton: Arc::new(Baton::new()),
            objects: Mutex::new(BTreeMap::new()),
            doomed: Mutex::new(Vec::new()),
            next: AtomicUsize::new(0),
        }
    }

    /// Drops the objects let go. Called by the thread running the state.
    fn reap(&self) {
        let doomed = core::mem::take(&mut *self.doomed.lock().unwrap_or_else(|e| e.into_inner()));
        if doomed.is_empty() {
            return;
        }
        let gone: Vec<_> = {
            let mut objects = self.objects.lock().unwrap_or_else(|e| e.into_inner());
            doomed
                .iter()
                .filter_map(|ctx| objects.remove(ctx))
                .collect()
        };
        drop(gone);
    }
}

/// The state's served objects, made on first use.
fn shared(lua: &Lua) -> Arc<Shared> {
    if let Some(s) = lua.app_data_ref::<Arc<Shared>>() {
        return Arc::clone(&s);
    }
    let s = Arc::new(Shared::new());
    lua.set_app_data(Arc::clone(&s));
    s
}

/// A call to a provider that this thread is inside: until it drops, a
/// thread that provider calls back from may run the state's served
/// objects. A state that serves none has nothing to hold.
pub(crate) struct OpenCall {
    shared: Arc<Shared>,
    open: Option<Outgoing>,
}

impl Drop for OpenCall {
    fn drop(&mut self) {
        drop(self.open.take());
        self.shared.reap();
    }
}

/// Marks this thread as inside a call to a provider.
pub(crate) fn outgoing(lua: &Lua) -> Option<OpenCall> {
    let shared = Arc::clone(&*lua.app_data_ref::<Arc<Shared>>()?);
    let open = Some(shared.baton.outgoing());
    Some(OpenCall { shared, open })
}

/// The tables a state's objects are served through, one per kind and set of
/// methods.
#[derive(Default)]
struct Tables(BTreeMap<(String, u32, String), Arc<ServedTable>>);

/// Serves the objects of one Lua state.
struct LuaServe {
    shared: Arc<Shared>,
}

impl Serve for LuaServe {
    fn call(
        &self,
        ctx: usize,
        kind: &KindDescription,
        slot: usize,
        args: Vec<Arg<'_>>,
    ) -> Result<Answer, ProviderError> {
        let _running = self
            .shared
            .baton
            .serve(true)
            .map_err(|why| ProviderError::new(Status::GUATIAO_ERR_BUSY, &why.words()))?;
        let gone = || ProviderError::new(Status::GUATIAO_ERR_GONE, "the Lua object is gone");
        let (weak, table) = self
            .shared
            .objects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&ctx)
            .map(|o| o.0.clone())
            .ok_or_else(gone)?;
        let lua = weak.try_upgrade().ok_or_else(gone)?;
        let described = &kind.slots()[slot];
        let answer = call_table(&lua, &table, described, args, None)?;
        Ok(match answer {
            Outcome::Nothing => Answer::Nothing,
            Outcome::Value(v) => Answer::Value(v),
            Outcome::Handed(o) => Answer::Object(o),
            Outcome::Table(kind, t) => {
                Answer::Object(object(&lua, &kind, t).map_err(|e| calls::provider_error(&e))?)
            }
        })
    }

    fn destroy(&self, ctx: usize) {
        self.shared
            .doomed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(ctx);
        // A state nobody can run now drops it when one next does.
        if let Ok(_running) = self.shared.baton.serve(false) {
            self.shared.reap();
        }
    }
}

/// Calls `table[slot](table, args...)` for a slot of `described`'s with
/// core's arguments, writes lent ones back, and answers what Lua answered.
pub(crate) fn call_table(
    lua: &Lua,
    table: &LuaTable,
    described: &guatiao::library::kind::SlotDescription,
    mut args: Vec<Arg<'_>>,
    memory: Option<u64>,
) -> Result<Outcome, ProviderError> {
    let bad = |e: LuaError| calls::provider_error(&e);
    // Lent objects first: each callable while the call runs.
    let lent: Vec<(usize, LentObject<'_>)> = args
        .iter()
        .enumerate()
        .filter_map(|(i, a)| match a {
            Arg::LentObject(o) => Some((i, *o)),
            _ => None,
        })
        .collect();
    sharing(lent, Vec::new(), |handles| {
        let mut values = Vec::with_capacity(args.len());
        let mut received = Vec::with_capacity(args.len());
        for (i, (arg, d)) in args.iter_mut().zip(described.args()).enumerate() {
            let (v, r) = if let Some(v) = calls::scalar_arg(lua, arg).map_err(bad)? {
                (v, Received::Plain)
            } else {
                match arg {
                    Arg::Value(Some(v)) => calls::received(lua, d.ty(), v).map_err(bad)?,
                    Arg::Value(None) => (LuaValue::Nil, Received::Plain),
                    Arg::Map(m) => {
                        calls::received(lua, d.ty(), &Value::from((*m).clone())).map_err(bad)?
                    }
                    Arg::List(l) => {
                        calls::received(lua, d.ty(), &Value::from((*l).clone())).map_err(bad)?
                    }
                    Arg::TakenValue(v) => calls::received(lua, d.ty(), v).map_err(bad)?,
                    Arg::TakenMap(m) => {
                        calls::received(lua, d.ty(), &Value::from(core::mem::take(m)))
                            .map_err(bad)?
                    }
                    Arg::TakenList(l) => {
                        calls::received(lua, d.ty(), &Value::from(core::mem::take(l)))
                            .map_err(bad)?
                    }
                    Arg::LentValue(v) => calls::received(lua, d.ty(), v).map_err(bad)?,
                    Arg::LentMap(m) => {
                        calls::received(lua, d.ty(), &Value::from((**m).clone())).map_err(bad)?
                    }
                    Arg::LentList(l) => {
                        calls::received(lua, d.ty(), &Value::from((**l).clone())).map_err(bad)?
                    }
                    Arg::Buffer(b) => calls::buffer(lua, b.to_vec()).map_err(bad)?,
                    Arg::Object(_) => {
                        let Arg::Object(o) = core::mem::replace(arg, Arg::Value(None)) else {
                            unreachable!("matched just above")
                        };
                        let kind = match d.ty() {
                            guatiao::library::kind::ArgType::Object { kind, .. } => kind.clone(),
                            _ => String::new(),
                        };
                        (
                            calls::object_handle(lua, &kind, o).map_err(bad)?,
                            Received::Plain,
                        )
                    }
                    Arg::LentObject(_) => {
                        let handle = handles
                            .iter()
                            .find(|(at, _)| *at == i)
                            .map(|(_, h)| h.clone())
                            .ok_or_else(|| {
                                ProviderError::new(
                                    Status::GUATIAO_ERR_INTERNAL,
                                    "a lend went missing",
                                )
                            })?;
                        let kind = match d.ty() {
                            guatiao::library::kind::ArgType::Object { kind, .. } => kind.clone(),
                            _ => String::new(),
                        };
                        let caller = calls::caller(lua, &kind).map_err(bad)?;
                        let ud = lua
                            .create_userdata(Handle {
                                held: Held::Lent(handle),
                                caller,
                            })
                            .map_err(bad)?;
                        (LuaValue::UserData(ud), Received::Plain)
                    }
                    _ => {
                        return Err(ProviderError::new(
                            Status::GUATIAO_ERR_UNSUPPORTED,
                            "an argument this binding does not carry",
                        ));
                    }
                }
            };
            values.push(v);
            received.push(r);
        }
        let results = protected_method(lua, table, described.name(), values, memory)?;
        // Lent trees and buffers back over the caller's.
        for ((arg, d), r) in args.iter_mut().zip(described.args()).zip(&received) {
            match (arg, calls::read_back(lua, d.ty(), r).map_err(bad)?) {
                (Arg::LentValue(v), Some(ReadBack::Tree(new))) => **v = new,
                (Arg::LentMap(m), Some(ReadBack::Tree(new))) => {
                    **m = Map::try_from(new).map_err(|_| {
                        ProviderError::new(
                            Status::GUATIAO_ERR_WRONG_KIND,
                            "a lent map came back as something else",
                        )
                    })?;
                }
                (Arg::LentList(l), Some(ReadBack::Tree(new))) => {
                    **l = List::try_from(new).map_err(|_| {
                        ProviderError::new(
                            Status::GUATIAO_ERR_WRONG_KIND,
                            "a lent list came back as something else",
                        )
                    })?;
                }
                (Arg::Buffer(b), Some(ReadBack::Bytes(new))) => {
                    let n = b.len().min(new.len());
                    b[..n].copy_from_slice(&new[..n]);
                }
                _ => {}
            }
        }
        calls::outcome(lua, described, results)
    })
}

/// Runs `f` with a handle on each lent object, each lend ending when `f`
/// returns.
fn sharing<R>(
    mut lent: Vec<(usize, LentObject<'_>)>,
    mut handles: Vec<(usize, LentHandle)>,
    f: impl FnOnce(Vec<(usize, LentHandle)>) -> R,
) -> R {
    match lent.pop() {
        None => f(handles),
        Some((i, object)) => object.share(move |handle| {
            handles.push((i, handle));
            sharing(lent, handles, f)
        }),
    }
}

/// `table[method](table, values...)` in a protected call: its results, or
/// the refusal its error comes to.
pub(crate) fn protected_method(
    lua: &Lua,
    table: &LuaTable,
    method: &str,
    values: Vec<LuaValue>,
    memory: Option<u64>,
) -> Result<LuaMultiValue, ProviderError> {
    let bad = |e: LuaError| calls::provider_error(&e);
    let f: LuaValue = table.get(method).map_err(bad)?;
    let LuaValue::Function(f) = f else {
        return Err(ProviderError::new(
            Status::GUATIAO_ERR_UNSUPPORTED,
            &format!("no method `{method}`"),
        ));
    };
    let mut all = LuaMultiValue::new();
    all.push_back(LuaValue::Function(f));
    all.push_back(LuaValue::Table(table.clone()));
    all.extend(values);
    protected(lua, all, memory)
}

/// `pcall(f, args...)`, so an error keeps the value it was raised with:
/// `all` is the function, then its arguments.
pub(crate) fn protected(
    lua: &Lua,
    all: LuaMultiValue,
    memory: Option<u64>,
) -> Result<LuaMultiValue, ProviderError> {
    let bad = |e: LuaError| calls::provider_error(&e);
    let pcall = pcall(lua).map_err(bad)?;
    let mut results: LuaMultiValue = pcall.call(all).map_err(bad)?;
    match results.pop_front() {
        Some(LuaValue::Boolean(true)) => Ok(results),
        _ => Err(calls::caught(
            &results.pop_front().unwrap_or(LuaValue::Nil),
            memory,
        )),
    }
}

/// The base library's `pcall`, kept before any library runs.
#[derive(Clone)]
struct Pcall(LuaFunction);

fn pcall(lua: &Lua) -> LuaResult<LuaFunction> {
    if let Some(p) = lua.app_data_ref::<Pcall>() {
        return Ok(p.0.clone());
    }
    let p: LuaFunction = lua.globals().raw_get("pcall")?;
    lua.set_app_data(Pcall(p.clone()));
    Ok(p)
}

/// Keeps `pcall` before code that could replace the global runs.
#[cfg(feature = "source")]
pub(crate) fn keep_pcall(lua: &Lua) -> LuaResult<()> {
    pcall(lua).map(drop)
}

/// `table` as an object of `kind`, served by `lua`'s state.
pub(crate) fn object(lua: &Lua, kind: &str, table: LuaTable) -> LuaResult<RawObject> {
    let described = calls::kind(lua, kind)?;
    if !described.object() {
        return Err(LuaError::runtime(format!("`{kind}` is not an object kind")));
    }
    let mut implemented = Vec::new();
    for slot in described.slots() {
        let has = matches!(table.get::<LuaValue>(slot.name())?, LuaValue::Function(_));
        if !has && slot.required() {
            return Err(LuaError::runtime(format!(
                "the table has no `{}`, which the `{kind}` kind requires",
                slot.name()
            )));
        }
        if has {
            implemented.push(slot.name().to_string());
        }
    }
    let key = (
        kind.to_string(),
        described.floor_hash(),
        implemented.join(","),
    );
    let shared = shared(lua);
    shared.reap();
    let known = lua
        .app_data_ref::<Tables>()
        .and_then(|t| t.0.get(&key).cloned());
    let served = match known {
        Some(t) => t,
        None => {
            let made = Arc::new(
                ServedTable::new(
                    Arc::clone(&described),
                    |slot| implemented.iter().any(|n| n == slot.name()),
                    Arc::new(LuaServe {
                        shared: Arc::clone(&shared),
                    }),
                    &Libffi,
                )
                .map_err(|e| LuaError::runtime(e.to_string()))?,
            );
            // An object may be destroyed after its state is gone, by
            // whoever holds it then: its table stays for the process.
            core::mem::forget(Arc::clone(&made));
            if lua.app_data_ref::<Tables>().is_none() {
                lua.set_app_data(Tables::default());
            }
            if let Some(mut tables) = lua.app_data_mut::<Tables>() {
                tables.0.insert(key, Arc::clone(&made));
            }
            made
        }
    };
    let ctx = shared.next.fetch_add(1, Ordering::Relaxed) + 1;
    shared
        .objects
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(ctx, OnBaton((lua.weak(), table)));
    served
        .object(ctx)
        .ok_or_else(|| LuaError::runtime(format!("`{kind}` is not an object kind")))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::thread;

    use guatiao::library::kind::Caller;

    use super::*;

    /// A state that knows the example kinds, and a table of the
    /// `listener` kind that keeps what it hears in the global `heard`.
    fn listening() -> (Lua, RawObject) {
        let lua = Lua::new();
        let kinds = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/greeter_kind/include/greeter_kind.kinds.json");
        calls::known(&lua)
            .expect("kinds")
            .kinds
            .load(&kinds, None)
            .expect("the example kinds");
        lua.globals()
            .set("heard", lua.create_table().expect("table"))
            .expect("set");
        let ear: LuaTable = lua
            .load(
                "return { heard = function(self, what) heard[#heard + 1] = what; \
                 if what == 'panic' then error('on request') end end }",
            )
            .eval()
            .expect("a table");
        let raw = object(&lua, "listener", ear).expect("served");
        (lua, raw)
    }

    /// Calls `heard(what)` on `raw` from a thread of its own.
    fn tell_from_a_thread(
        lua: &Lua,
        raw: RawObject,
        what: &'static str,
    ) -> (RawObject, Result<Answer, ProviderError>) {
        let kind = calls::kind(lua, "listener").expect("known");
        let (slot, _) = kind.slot("heard").expect("a slot");
        let caller = Caller::new(kind, &Libffi).expect("a caller");
        thread::spawn(move || {
            let mut raw = raw;
            let answer = raw.call(&caller, slot, vec![Arg::Str(what)]);
            (raw, answer)
        })
        .join()
        .expect("joined")
    }

    fn heard(lua: &Lua) -> Vec<String> {
        let t: LuaTable = lua.globals().get("heard").expect("heard");
        t.sequence_values::<String>()
            .map(|s| s.expect("text"))
            .collect()
    }

    #[test]
    fn a_thread_the_provider_calls_from_runs_the_table_while_its_owner_is_in_a_call() {
        let (lua, raw) = listening();
        let open = outgoing(&lua).expect("a state that serves an object");
        let (raw, answer) = tell_from_a_thread(&lua, raw, "hello");
        answer.expect("served");
        drop(open);
        assert_eq!(heard(&lua), ["hello"]);
        drop(raw);
    }

    #[test]
    fn a_call_when_its_owner_is_in_no_call_is_refused_not_waited_for() {
        let (lua, raw) = listening();
        let (raw, answer) = tell_from_a_thread(&lua, raw, "nobody");
        let e = answer.expect_err("refused");
        assert_eq!(e.status, Status::GUATIAO_ERR_BUSY);
        assert!(heard(&lua).is_empty());
        // And once the owner is in a call again, it is served.
        let open = outgoing(&lua).expect("served");
        let (raw, answer) = tell_from_a_thread(&lua, raw, "now");
        answer.expect("served");
        drop(open);
        assert_eq!(heard(&lua), ["now"]);
        drop(raw);
    }

    #[test]
    fn the_owner_calling_its_own_table_runs_it_there_and_then() {
        let (lua, mut raw) = listening();
        let kind = calls::kind(&lua, "listener").expect("known");
        let (slot, _) = kind.slot("heard").expect("a slot");
        let caller = Caller::new(kind, &Libffi).expect("a caller");
        raw.call(&caller, slot, vec![Arg::Str("here")])
            .expect("served");
        assert_eq!(heard(&lua), ["here"]);
    }

    #[test]
    fn calls_from_several_threads_are_served_one_at_a_time() {
        let (lua, first) = listening();
        let kind = calls::kind(&lua, "listener").expect("known");
        let (slot, _) = kind.slot("heard").expect("a slot");
        let ear: LuaTable = lua
            .load("return { heard = function(self, what) heard[#heard + 1] = what end }")
            .eval()
            .expect("a table");
        let mut objects = vec![first];
        for _ in 1..4 {
            objects.push(object(&lua, "listener", ear.clone()).expect("served"));
        }
        let open = outgoing(&lua).expect("served");
        let threads: Vec<_> = objects
            .into_iter()
            .map(|mut raw| {
                let caller = Caller::new(Arc::clone(&kind), &Libffi).expect("a caller");
                thread::spawn(move || {
                    for _ in 0..25 {
                        raw.call(&caller, slot, vec![Arg::Str("x")])
                            .expect("served");
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().expect("joined");
        }
        drop(open);
        assert_eq!(heard(&lua).len(), 100);
    }

    #[test]
    fn a_table_that_raises_answers_a_refusal_and_the_state_goes_on() {
        let (lua, raw) = listening();
        let open = outgoing(&lua).expect("served");
        let (raw, answer) = tell_from_a_thread(&lua, raw, "panic");
        let e = answer.expect_err("the table raised");
        assert_eq!(e.status, Status::GUATIAO_ERR_INTERNAL);
        let (raw, answer) = tell_from_a_thread(&lua, raw, "after");
        answer.expect("served");
        drop(open);
        assert_eq!(heard(&lua), ["panic", "after"]);
        drop(raw);
    }

    #[test]
    fn an_object_let_go_from_a_thread_that_cannot_run_the_state_is_dropped_later() {
        let (lua, raw) = listening();
        // Dropped on another thread while the owner is in no call: kept
        // for the thread that next runs the state.
        thread::spawn(move || drop(raw)).join().expect("joined");
        let shared = shared(&lua);
        assert_eq!(shared.objects.lock().unwrap().len(), 1);
        shared.reap();
        assert_eq!(shared.objects.lock().unwrap().len(), 0);
    }
}
