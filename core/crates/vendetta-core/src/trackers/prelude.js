// Runs before the plugin and gives it `ctx`. Everything here is private to the core; plugins see only sdk/vendetta.d.ts.
(() => {
  const { __fetch: fetch, __ask: ask, __log: log } = globalThis;
  delete globalThis.__fetch;
  delete globalThis.__ask;
  delete globalThis.__log;

  /** Something that went wrong in the app. Only its `number` counts there, so a plugin can't make one up. */
  class HostError extends Error {
    constructor({ number, error }) {
      super(error.reason ?? error.kind);
      this.name = "HostError";
      Object.assign(this, error, { number });
    }
  }

  const encode = (query) => {
    const parts = [];
    for (const [key, value] of Object.entries(query ?? {})) {
      for (const v of Array.isArray(value) ? value : [value]) {
        if (v !== undefined && v !== null) parts.push(`${encodeURIComponent(key)}=${encodeURIComponent(v)}`);
      }
    }
    return parts.join("&");
  };

  /** `isAwaited` says whether the user is waiting for the call that sends the requests. */
  const createHttp = (isAwaited) => {
    const http = Object.freeze({
      async request(url, options = {}) {
        const query = encode(options.query);
        const full = query ? url + (url.includes("?") ? "&" : "?") + query : url;
        const [meta, body] = await fetch(JSON.stringify({
          url: full,
          method: options.method ?? "GET",
          headers: options.headers ?? {},
          body: options.body ?? null,
          cacheSeconds: options.cacheSeconds ?? 0,
          canWait: options.canWait === true,
          isAwaited,
        }));
        const { failed, ...response } = JSON.parse(meta);
        if (failed) throw new HostError(failed);
        return { ...response, body };
      },
      async json(url, options) {
        const { body } = await http.request(url, options);
        try {
          return JSON.parse(body);
        } catch {
          throw new Error(`${url} did not return JSON`);
        }
      },
    });
    return http;
  };
  const [awaitedHttp, backgroundHttp] = [createHttp(true), createHttp(false)];

  /** For the code of sections: what the tracker itself shows. */
  const question = async (what) => {
    const [failed, answer] = await ask(JSON.stringify(what));
    if (failed) throw new HostError(JSON.parse(failed));
    return JSON.parse(answer);
  };
  const tracker = ask && Object.freeze({
    section: (page, section, selected = {}, cursor = null) => question({ type: "section", page: typeof page === "string" ? { id: page } : page, section, selected, cursor }),
    search: (query, filters = {}, cursor = null) => question({ type: "search", query, filters, cursor }),
  });

  const memory = new Map();
  /** Keeps a computed value in memory, and lets callers that arrive together share the work. */
  const memo = (key, seconds, compute) => {
    const hit = memory.get(key);
    if (hit && hit.expires > Date.now()) return hit.value;
    for (const [k, v] of memory) if (v.expires <= Date.now()) memory.delete(k);
    const value = Promise.resolve().then(compute);
    const entry = { value, expires: Date.now() + seconds * 1000, isFinished: false };
    memory.set(key, entry);
    value.then(() => (entry.isFinished = true), () => memory.get(key) === entry && memory.delete(key));
    return value;
  };
  /** For after something was stopped: it never says so, and whoever asks for what it computed would wait for good. */
  globalThis.__forgetUnfinished = () => {
    for (const [key, entry] of memory) if (!entry.isFinished) memory.delete(key);
  };

  const text = (args) => args.map((a) => (typeof a === "string" ? a : JSON.stringify(a))).join(" ");
  globalThis.console = Object.freeze({
    log: (...args) => log(text(args)),
    warn: (...args) => log("warning: " + text(args)),
    error: (...args) => log("error: " + text(args)),
  });

  globalThis.__call = async (plugin, path, args, environment, isAwaited) => {
    try {
      const ctx = Object.freeze({ ...JSON.parse(environment), http: isAwaited ? awaitedHttp : backgroundHttp, memo, ...(tracker && { tracker }) });
      let owner = plugin;
      let target = plugin;
      // Trackers don't have to have those that end in a question mark.
      const [names, isOptional] = [path.replace(/\?$/, ""), path.endsWith("?")];
      for (const name of names.split(".")) [owner, target] = [target, target?.[name]];
      // And what never changes doesn't have to be a function.
      if (typeof target !== "function" && isOptional) return JSON.stringify({ value: Array.isArray(target) ? target : null });
      if (typeof target !== "function") throw new Error(`The plugin has no ${path} function`);
      const value = await target.apply(owner, [...JSON.parse(args), ctx]);
      return JSON.stringify({ value: value ?? null });
    } catch (e) {
      if (e instanceof HostError) return JSON.stringify({ failed: e.number });
      log(`error in ${path}: ${e}\n${e?.stack ?? ""}`);
      return JSON.stringify({ threw: String(e?.message ?? e) });
    }
  };
})();
