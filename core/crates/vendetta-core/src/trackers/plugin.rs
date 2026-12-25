//! Runs one plugin's JavaScript in its own QuickJS runtime.

use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::Poll;
use std::time::Instant;

use futures_channel::oneshot;
use futures_util::task::AtomicWaker;
use rquickjs::prelude::{Async, List};
use rquickjs::{AsyncContext, AsyncRuntime, CatchResultExt, Ctx, Function, Module, Object, Promise, Value};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};
use crate::net::{HttpRequest, Net};
use crate::trackers::auth::Session;

const MEMORY_LIMIT: usize = 256 << 20;
const STACK_LIMIT: usize = 1 << 20;
/// Longest a plugin may compute without waiting for anything.
const BUSY_LIMIT_MS: u64 = 5_000;

/// Answers what code asks the app for, as JSON.
pub trait Host: Send + Sync {
    fn ask(&self, question: String) -> Pin<Box<dyn Future<Output = Result<String>> + Send>>;
}

pub struct Plugin {
    context: AsyncContext,
    busy: Busy,
    driver: Driver,
    pub session: Option<Arc<Session>>,
    /// Dropping it ends the thread from `drive`.
    _running: oneshot::Sender<()>,
}

/// Remembers when JavaScript last got control.
#[derive(Clone)]
struct Busy {
    epoch: Instant,
    since: Arc<AtomicU64>,
}
impl Busy {
    fn touch(&self) {
        self.since.store(self.epoch.elapsed().as_millis() as u64, Ordering::Relaxed);
    }
    fn exceeded(&self) -> bool {
        self.epoch.elapsed().as_millis() as u64 > self.since.load(Ordering::Relaxed) + BUSY_LIMIT_MS
    }
}

/// The runtime only wakes whoever looked at it last. That has to be the thread from `drive`: a call may be over, or
/// cancelled, when the answer to someone else's request arrives, and then nobody would ever hear of it.
#[derive(Clone, Default)]
struct Driver(Arc<AtomicWaker>);
impl Drop for Driver {
    fn drop(&mut self) {
        self.0.wake();
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub app_version: String,
    pub locale: String,
    pub settings: PluginSettings,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginSettings {
    pub mature_content: bool,
    /// Whoever released a chapter stays out of everything.
    pub hides_groups: bool,
    /// Those from the tracker's manifest, by id.
    pub own: std::collections::BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FetchOptions {
    url: String,
    method: String,
    headers: std::collections::HashMap<String, String>,
    body: Option<String>,
    cache_seconds: u32,
    can_wait: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Outcome<T> {
    Value(T),
    Error(CoreError),
}

impl Plugin {
    /// `name` labels the plugin's thread in debuggers and crash reports.
    pub async fn load(name: &str, source: String, net: Arc<Net>, host: Option<Arc<dyn Host>>) -> Result<Self> {
        let runtime = AsyncRuntime::new().map_err(CoreError::internal)?;
        runtime.set_memory_limit(MEMORY_LIMIT).await;
        runtime.set_max_stack_size(STACK_LIMIT).await;
        let busy = Busy { epoch: Instant::now(), since: Arc::default() };
        busy.touch();
        let watch = busy.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || watch.exceeded()))).await;
        let context = AsyncContext::full(&runtime).await.map_err(CoreError::internal)?;

        let session = net.session.clone();
        let driver = Driver::default();
        let running = drive(name, &runtime, driver.0.clone())?;
        let inner = busy.clone();
        run(&context, &driver, async move |ctx: Ctx<'_>| start(ctx, source, net, host, inner).await).await?;
        Ok(Self { context, busy, driver, session, _running: running })
    }

    /// Calls an exported function such as `section` or `search.query` with JSON arguments.
    pub async fn call<T: DeserializeOwned>(
        &self,
        path: &'static str,
        args: impl Serialize,
        environment: &Environment,
    ) -> Result<T> {
        let args = serde_json::to_string(&args).map_err(CoreError::internal)?;
        let environment = serde_json::to_string(environment).map_err(CoreError::internal)?;
        let busy = self.busy.clone();
        let text = run(&self.context, &self.driver, async move |ctx: Ctx<'_>| {
            // Not before it is this one's turn, or a call that waits would give more time to one that never ends.
            busy.touch();
            let globals = ctx.globals();
            let call: Function = globals.get("__call")?;
            let plugin: Value = globals.get("__plugin")?;
            let promise: Promise = call.call((plugin, path, args, environment))?;
            promise.into_future::<String>().await
        })
        .await?;
        match serde_json::from_str(&text) {
            Ok(Outcome::Value(v)) => Ok(v),
            Ok(Outcome::Error(e)) => Err(e),
            Err(e) => Err(CoreError::plugin(format!("The plugin's {path} returned something unexpected: {e}"))),
        }
    }
}

/// Requests made by plugins belong to the runtime, not to the call that started them. Without a driver of their own
/// they would stall whenever that call is cancelled.
fn drive(name: &str, runtime: &AsyncRuntime, waker: Arc<AtomicWaker>) -> Result<oneshot::Sender<()>> {
    let (running, mut stopped) = oneshot::channel();
    let mut driver = Box::pin(runtime.drive());
    let work = std::future::poll_fn(move |cx| {
        waker.register(cx.waker());
        if Pin::new(&mut stopped).poll(cx).is_ready() {
            return Poll::Ready(());
        }
        loop {
            match driver.as_mut().poll(cx) {
                // One failed job, such as a stopped endless loop, doesn't end the plugin.
                Poll::Ready(Err(_)) => continue,
                Poll::Ready(Ok(())) => return Poll::Ready(()),
                Poll::Pending => return Poll::Pending,
            }
        }
    });
    std::thread::Builder::new()
        .name(name.into())
        .stack_size(4 << 20)
        .spawn(move || futures_executor::block_on(work))?;
    Ok(running)
}

/// Runs `f` inside the context and turns JavaScript exceptions into errors.
async fn run<F, T>(context: &AsyncContext, driver: &Driver, f: F) -> Result<T>
where
    F: for<'js> AsyncFnOnce(Ctx<'js>) -> rquickjs::Result<T> + Send + 'static,
    T: Send + 'static,
{
    // Also when the call is cancelled.
    let _last = driver.clone();
    let mut call = pin!(context.async_with(async move |ctx| f(ctx.clone()).await.catch(&ctx).map_err(CoreError::plugin)));
    let result = std::future::poll_fn(|cx| {
        let progress = call.as_mut().poll(cx);
        driver.0.wake();
        progress
    });
    result.await.map_err(CoreError::internal)?
}

async fn start(ctx: Ctx<'_>, source: String, net: Arc<Net>, host: Option<Arc<dyn Host>>, busy: Busy) -> rquickjs::Result<()> {
    let globals = ctx.globals();
    let platform = net.platform.clone();
    let file = if host.is_some() { "code.js" } else { "plugin.js" };
    if let Some(host) = host {
        let busy = busy.clone();
        let ask = move |question: String| {
            let (host, busy) = (host.clone(), busy.clone());
            async move {
                let answer = host.ask(question).await;
                busy.touch();
                match answer {
                    Ok(text) => List((String::new(), text)),
                    Err(error) => List((serde_json::json!(error).to_string(), String::new())),
                }
            }
        };
        globals.set("__ask", Function::new(ctx.clone(), Async(ask))?)?;
    }
    globals.set("__log", Function::new(ctx.clone(), move |message: String| platform.log(message))?)?;
    globals.set(
        "__fetch",
        Function::new(
            ctx.clone(),
            Async(move |options: String| {
                let (net, busy) = (net.clone(), busy.clone());
                async move {
                    let result = fetch(&net, &options).await;
                    busy.touch();
                    let (meta, body) = match result {
                        Ok((status, headers, body)) => {
                            (serde_json::json!({ "status": status, "headers": headers }), body)
                        }
                        Err(error) => (serde_json::json!({ "error": error }), String::new()),
                    };
                    List((meta.to_string(), body))
                }
            }),
        )?,
    )?;
    ctx.eval::<(), _>(include_str!("prelude.js"))?;
    let (module, ready) = Module::declare(ctx.clone(), file, source)?.eval()?;
    ready.into_future::<()>().await?;
    let plugin: Object = module.namespace()?.get("default")?;
    globals.set("__plugin", plugin)
}

async fn fetch(net: &Net, options: &str) -> Result<(u16, std::collections::HashMap<String, String>, String)> {
    let o: FetchOptions = serde_json::from_str(options).map_err(CoreError::plugin)?;
    let request = HttpRequest {
        url: o.url,
        method: o.method,
        headers: o.headers,
        body: o.body.map(String::into_bytes),
        allowed_hosts: vec![],
        cookies: true,
        timeout_seconds: 0,
    };
    let response = net.send(request, o.cache_seconds, o.can_wait).await?;
    let body = String::from_utf8(response.body).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    Ok((response.status, response.headers, body))
}
