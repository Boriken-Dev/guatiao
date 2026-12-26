// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A kind that grew, through tables built at run time with libffi: served
//! from the description of either generation and called as the trait of
//! either, and a compiled table of either called from the description of
//! the other. The basket a host hands over is read by the served side by
//! the same rules.

extern crate alloc;

use alloc::sync::Arc;
use std::sync::Mutex;

use guatiao::Status;
use guatiao::library::kind::{
    Answer, Arg, Caller, DescribedRemote, KindDescription, LibraryParts, ProviderParts, Serve,
    ServedTable,
};
use guatiao::library::{KindTable, ProviderError, Registry};
use guatiao_libffi::Libffi;

/// A kind as `#[guatiao::kind]` describes it.
fn described(json: &str) -> Arc<KindDescription> {
    let value = guatiao_serde::text::json::from_str(
        json,
        guatiao::Alloc::rust(),
        guatiao_serde::Presentation::new(),
    )
    .expect("JSON");
    Arc::new(KindDescription::from_value(&value).expect("a description"))
}

fn shelf(grown: bool) -> Arc<KindDescription> {
    described(&if grown {
        shelf_kind::ShelfVtable::description()
    } else {
        shelf_kind_born::ShelfVtable::description()
    })
}

fn basket(grown: bool) -> Arc<KindDescription> {
    described(&if grown {
        shelf_kind::BasketVtable::description()
    } else {
        shelf_kind_born::BasketVtable::description()
    })
}

/// A shelf served from a description: it packs through `put_many` and
/// falls back to `put` when the basket's table does not offer it.
struct Engine {
    /// Calls a basket as generation 1 describes it.
    basket: Caller,
}

impl Serve for Engine {
    fn call(
        &self,
        _ctx: usize,
        kind: &KindDescription,
        slot: usize,
        mut args: Vec<Arg<'_>>,
    ) -> Result<Answer, ProviderError> {
        match kind.slots()[slot].name() {
            "count" => Ok(Answer::Uint(3)),
            "capacity" => Ok(Answer::Uint(12)),
            "pack" => {
                let Some(Arg::Object(mut basket)) = args.pop() else {
                    panic!("a taken basket");
                };
                let (put, _) = self.basket.kind().slot("put").expect("a slot");
                let (put_many, _) = self.basket.kind().slot("put_many").expect("a slot");
                for item in ["apple", "pear", "fig"] {
                    match basket.call(&self.basket, put_many, vec![Arg::Str(item), Arg::Uint(2)]) {
                        Ok(_) => {}
                        Err(e) if e.status == Status::GUATIAO_ERR_UNSUPPORTED => {
                            basket.call(&self.basket, put, vec![Arg::Str(item)])?;
                            basket.call(&self.basket, put, vec![Arg::Str(item)])?;
                        }
                        Err(e) => return Err(e),
                    }
                }
                Ok(Answer::Uint(6))
            }
            other => panic!("{other}"),
        }
    }

    fn destroy(&self, _ctx: usize) {}
}

/// A registry serving a shelf built at run time from the description of
/// generation 1 (`grown`) or 0.
fn serving(grown: bool) -> Registry {
    let engine = Arc::new(Engine {
        basket: Caller::new(basket(true), &Libffi).expect("interfaces"),
    });
    let serve: Arc<dyn Serve> = engine;
    let table = ServedTable::new(shelf(grown), |_| true, serve, &Libffi).expect("built");
    let provider = ProviderParts::builder("engine_shelf")
        .kinds(&["shelf"])
        .table(table.kind_table())
        .ctx(core::ptr::without_provenance_mut(1))
        .keep(table)
        .build();
    let mut registry = Registry::new("grown-kinds", "1.0");
    registry
        .register_local("engine", |_| {
            Some(LibraryParts::new("engine", "1.0.0", vec![provider]))
        })
        .expect("registered");
    registry
}

type Told = Arc<Mutex<Vec<String>>>;

struct GrownBasket(Told);

impl shelf_kind::BasketOffers for GrownBasket {}

impl shelf_kind::Basket for GrownBasket {
    fn put(&mut self, item: &str) -> Result<(), ProviderError> {
        self.0.lock().unwrap().push(item.to_string());
        Ok(())
    }

    fn put_many(&mut self, item: &str, times: u64) -> Result<(), ProviderError> {
        self.0.lock().unwrap().push(format!("{item}*{times}"));
        Ok(())
    }
}

struct BornBasket(Told);

impl shelf_kind_born::Basket for BornBasket {
    fn put(&mut self, item: &str) -> Result<(), ProviderError> {
        self.0.lock().unwrap().push(item.to_string());
        Ok(())
    }
}

fn one_at_a_time() -> Vec<String> {
    ["apple", "apple", "pear", "pear", "fig", "fig"]
        .map(String::from)
        .to_vec()
}

/// A host of generation 1 over a table built from `grown`'s description.
fn grown_host(registry: &Registry) -> (usize, Vec<String>, Option<u64>) {
    use shelf_kind::{Basket, Shelf, ShelfSlot};
    let offer = registry
        .offer::<dyn Shelf>("engine_shelf")
        .expect("filed")
        .expect("the table validates");
    let generations = offer.generations();
    let shelf = offer.default_instance().expect("an instance");
    assert_eq!(shelf.count(), 3);
    let told = Told::default();
    let packed = shelf
        .pack(GrownBasket(Arc::clone(&told)).into_object())
        .expect("packed");
    assert_eq!(packed, 6);
    let capacity = shelf
        .has_slot(ShelfSlot::Capacity)
        .then(|| shelf.capacity());
    let told = told.lock().unwrap().clone();
    (generations, told, capacity)
}

/// A host of generation 0 over the same.
fn born_host(registry: &Registry) -> (usize, Vec<String>) {
    use shelf_kind_born::{Basket, Shelf};
    let offer = registry
        .offer::<dyn Shelf>("engine_shelf")
        .expect("filed")
        .expect("the table validates");
    let generations = offer.generations();
    let shelf = offer.default_instance().expect("an instance");
    assert_eq!(shelf.count(), 3);
    let told = Told::default();
    shelf
        .pack(BornBasket(Arc::clone(&told)).into_object())
        .expect("packed");
    let told = told.lock().unwrap().clone();
    (generations, told)
}

#[test]
fn a_table_served_at_generation_1_is_called_from_either() {
    let registry = serving(true);
    assert_eq!(
        grown_host(&registry),
        (
            2,
            ["apple*2", "pear*2", "fig*2"].map(String::from).to_vec(),
            Some(12)
        )
    );
    // The basket a host of generation 0 hands over has no `put_many`:
    // the served side finds it absent and puts one at a time.
    assert_eq!(born_host(&registry), (1, one_at_a_time()));
}

#[test]
fn a_table_served_at_generation_0_is_called_from_either() {
    let registry = serving(false);
    // Generation 0's table: `capacity` absent, and `put_many` still called
    // on the newer basket, which the served side's caller knows.
    let (generations, told, capacity) = grown_host(&registry);
    assert_eq!((generations, capacity), (1, None));
    assert_eq!(told, ["apple*2", "pear*2", "fig*2"]);
    assert_eq!(born_host(&registry), (1, one_at_a_time()));
}

/// A compiled shelf of generation 1.
#[derive(Default)]
struct Grown;

impl shelf_kind::ShelfOffers for Grown {}

impl shelf_kind::Shelf for Grown {
    fn count(&self) -> u64 {
        3
    }
    fn pack(
        &self,
        _basket: guatiao::library::Object<dyn shelf_kind::Basket>,
    ) -> Result<u64, ProviderError> {
        Ok(0)
    }
    fn capacity(&self) -> u64 {
        12
    }
}

/// A compiled shelf of generation 0.
#[derive(Default)]
struct Born;

impl shelf_kind_born::Shelf for Born {
    fn count(&self) -> u64 {
        3
    }
    fn pack(
        &self,
        _basket: guatiao::library::Object<dyn shelf_kind_born::Basket>,
    ) -> Result<u64, ProviderError> {
        Ok(0)
    }
}

static GROWN: Grown = Grown;
static GROWN_TABLE: shelf_kind::ShelfVtable = shelf_kind::ShelfVtable::of::<Grown>();
static BORN: Born = Born;
static BORN_TABLE: shelf_kind_born::ShelfVtable = shelf_kind_born::ShelfVtable::of::<Born>();

/// A registry offering a compiled table, `grown` or born.
fn compiled(grown: bool) -> Registry {
    let (table, size, ctx) = if grown {
        (
            (&GROWN_TABLE as *const shelf_kind::ShelfVtable).cast(),
            size_of::<shelf_kind::ShelfVtable>(),
            (&GROWN as *const Grown).cast_mut().cast(),
        )
    } else {
        (
            (&BORN_TABLE as *const shelf_kind_born::ShelfVtable).cast(),
            size_of::<shelf_kind_born::ShelfVtable>(),
            (&BORN as *const Born).cast_mut().cast(),
        )
    };
    let parts = ProviderParts::builder("compiled_shelf")
        .kinds(&["shelf"])
        .table(KindTable::new("shelf", table, size))
        .ctx(ctx)
        .build();
    let mut registry = Registry::new("grown-kinds", "1.0");
    registry
        .register_local("compiled", |_| {
            Some(LibraryParts::new("compiled", "1.0.0", vec![parts]))
        })
        .expect("registered");
    registry
}

fn described_remote(registry: &Registry, grown: bool) -> DescribedRemote {
    let provider = registry.provider("compiled_shelf").expect("registered");
    let caller = Arc::new(Caller::new(shelf(grown), &Libffi).expect("interfaces"));
    DescribedRemote::new(provider.view(), caller).expect("its table fits")
}

#[test]
fn a_compiled_table_of_either_generation_is_called_from_either_description() {
    // Generation 1's description over each table.
    let over_grown = described_remote(&compiled(true), true);
    let over_born = described_remote(&compiled(false), true);
    let (capacity, _) = over_grown.kind().slot("capacity").expect("a slot");
    assert_eq!(over_grown.generations(), 2);
    assert!(over_grown.implements(capacity));
    assert!(matches!(
        over_grown.call(capacity, Vec::new()),
        Ok(Answer::Uint(12))
    ));
    assert_eq!(over_born.generations(), 1);
    assert!(!over_born.implements(capacity));
    let refused = over_born.call(capacity, Vec::new()).unwrap_err();
    assert_eq!(refused.status, Status::GUATIAO_ERR_UNSUPPORTED);
    assert_eq!(
        refused.message(),
        "the table ends before `capacity`, of generation 1: it was built before the kind grew it"
    );
    // Generation 0's description reads what it knows of the newer table.
    let older = described_remote(&compiled(true), false);
    assert_eq!(older.generations(), 1);
    assert!(matches!(
        older.call_named("count", Vec::new()),
        Ok(Answer::Uint(3))
    ));
}
