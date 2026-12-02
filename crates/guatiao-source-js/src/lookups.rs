// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `guatiao/host`: a library asks the host that loaded it for providers.
//!
//! `providers(kind)` and `get(key)` answer views (a provider as it
//! declares itself, and whether it can run); `bind(view, kind)` answers
//! the provider's table as a handle whose methods are the kind's slots,
//! the handle an object a host lends is. A view holds the host's pin on
//! its provider's library until the script lets it go, and so does a
//! bound handle.

use alloc::rc::Rc;

use guatiao::Status;
use guatiao::library::kind::{DescribedRemote, KindMismatch};
use guatiao::library::{Host, ProviderError, ProviderView};
use guatiao_bridge::Held;
use rquickjs::{Array, Ctx, Function, Object, Result, Symbol, Value as Js};

use crate::host::{self, Shared, context_key, throw};
use crate::prelude;

/// Leaves `providers`, `get` and `bind` on the script's core object, for
/// the `guatiao/host` module to export.
pub(crate) fn install<'js>(ctx: &Ctx<'js>, shared: &Rc<Shared>, host: Option<Host>) -> Result<()> {
    // No function holds a value of this context: one that did would keep
    // the context alive through itself. A view's key lives on the core
    // object and is read back on each call.
    let core: Object<'js> = ctx.globals().get(prelude::key(ctx)?)?;
    core.set(VIEW_KEY, Symbol::new(ctx.clone())?)?;
    let object = Object::new(ctx.clone())?;

    let list_shared = Rc::clone(shared);
    object.set(
        "providers",
        Function::new(ctx.clone(), move |ctx: Ctx<'js>, kind: String| {
            providers(&ctx, &list_shared, host, &kind)
        })?,
    )?;

    let get_shared = Rc::clone(shared);
    object.set(
        "get",
        Function::new(ctx.clone(), move |ctx: Ctx<'js>, key: String| {
            get(&ctx, &get_shared, host, &key)
        })?,
    )?;

    let bind_shared = Rc::clone(shared);
    object.set(
        "bind",
        Function::new(
            ctx.clone(),
            move |ctx: Ctx<'js>, view: Js<'js>, kind: String| {
                bind(&ctx, &bind_shared, &view, &kind)
            },
        )?,
    )?;

    core.set("host", object)
}

/// Where the core object keeps the symbol a view's id is stored under.
const VIEW_KEY: &str = "viewKey";

fn view_key<'js>(ctx: &Ctx<'js>) -> Result<Symbol<'js>> {
    let core: Object<'js> = ctx.globals().get(prelude::key(ctx)?)?;
    core.get(VIEW_KEY)
}

/// A refusal a script catches, thrown as its status's `GuatiaoError`.
fn refuse<'js>(ctx: &Ctx<'js>, shared: &Shared, error: &ProviderError) -> rquickjs::Error {
    match prelude::core(ctx, shared.bounds) {
        Ok(core) => throw(ctx, &core, error),
        Err(e) => e,
    }
}

fn lookup_failed(status: Status, what: &str) -> ProviderError {
    let words = match status {
        Status::GUATIAO_ERR_NULL => format!("{what}: the host offers no services"),
        Status::GUATIAO_ERR_GONE => format!("{what}: the host's registry is gone"),
        other => format!("{what}: the host answered {other:?}"),
    };
    ProviderError::new(status, &words)
}

fn providers<'js>(
    ctx: &Ctx<'js>,
    shared: &Rc<Shared>,
    host: Option<Host>,
    kind: &str,
) -> Result<Array<'js>> {
    let host = host.ok_or_else(|| {
        refuse(
            ctx,
            shared,
            &lookup_failed(Status::GUATIAO_ERR_NULL, "providers"),
        )
    })?;
    let found = host
        .list(kind)
        .map_err(|s| refuse(ctx, shared, &lookup_failed(s, "providers")))?;
    let out = Array::new(ctx.clone())?;
    for (at, view) in found.into_iter().enumerate() {
        out.set(at, view_object(ctx, shared, view)?)?;
    }
    Ok(out)
}

fn get<'js>(
    ctx: &Ctx<'js>,
    shared: &Rc<Shared>,
    host: Option<Host>,
    key: &str,
) -> Result<Object<'js>> {
    let host =
        host.ok_or_else(|| refuse(ctx, shared, &lookup_failed(Status::GUATIAO_ERR_NULL, "get")))?;
    match host.get(key) {
        Ok(Some(view)) => view_object(ctx, shared, view),
        Ok(None) => Err(refuse(
            ctx,
            shared,
            &ProviderError::new(
                Status::GUATIAO_ERR_NOT_FOUND,
                &format!("no provider is filed under `{key}`"),
            ),
        )),
        Err(s) => Err(refuse(ctx, shared, &lookup_failed(s, "get"))),
    }
}

/// A script's object for a provider the host answered: what it declares,
/// and `available()` and `whyNot()`, asked of the provider each time.
fn view_object<'js>(
    ctx: &Ctx<'js>,
    shared: &Rc<Shared>,
    view: ProviderView,
) -> Result<Object<'js>> {
    let view = Rc::new(view);
    let object = Object::new(ctx.clone())?;
    object.set("key", view.id())?;
    object.set("displayName", view.display_name())?;
    object.set("version", view.version().unwrap_or(""))?;
    let kinds = Array::new(ctx.clone())?;
    for (at, kind) in view.kinds().iter().enumerate() {
        kinds.set(at, kind.as_str())?;
    }
    object.set("kinds", kinds)?;
    let asked = Rc::clone(&view);
    object.set(
        "available",
        Function::new(ctx.clone(), move || asked.available().is_ok())?,
    )?;
    let asked = Rc::clone(&view);
    object.set(
        "whyNot",
        Function::new(ctx.clone(), move || {
            asked.available().err().map(|why| {
                if why.is_empty() {
                    "unavailable".to_string()
                } else {
                    why.to_string()
                }
            })
        })?,
    )?;
    let id = shared.register_view(context_key(ctx), &view);
    object.set(view_key(ctx)?.as_atom(), id as f64)?;
    Ok(object)
}

/// The view a script handed back, if this context made it.
fn view_of<'js>(ctx: &Ctx<'js>, shared: &Shared, value: &Js<'js>) -> Option<Rc<ProviderView>> {
    let object = value.as_object()?;
    let id: f64 = object.get(view_key(ctx).ok()?.as_atom()).ok()?;
    shared.find_view(id as u64, context_key(ctx))
}

fn bind<'js>(
    ctx: &Ctx<'js>,
    shared: &Rc<Shared>,
    view: &Js<'js>,
    kind: &str,
) -> Result<Object<'js>> {
    let refused = |e: ProviderError| refuse(ctx, shared, &e);
    let Some(view) = view_of(ctx, shared, view) else {
        return Err(refused(ProviderError::new(
            Status::GUATIAO_ERR_BAD_VALUE,
            "the first argument is a provider `providers` or `get` answered",
        )));
    };
    let caller = shared.caller(kind).map_err(refused)?;
    let remote = DescribedRemote::new(&view, caller.clone()).map_err(|e| {
        let status = match e {
            KindMismatch::NoTable => Status::GUATIAO_ERR_NOT_FOUND,
            _ => Status::GUATIAO_ERR_WRONG_KIND,
        };
        refused(ProviderError::new(
            status,
            &format!("`{}` as `{kind}`: {e}", view.id()),
        ))
    })?;
    host::handle_object(ctx, shared, caller, Held::Provider(remote)).map(|(object, _)| object)
}
