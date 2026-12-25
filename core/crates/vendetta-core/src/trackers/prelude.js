// Runs before the plugin and gives it `ctx`. Everything here is private to the core; plugins see only sdk/vendetta.d.ts.
(() => {
  const { __fetch: fetch, __ask: ask, __log: log } = globalThis;
  delete globalThis.__fetch;
  delete globalThis.__ask;
  delete globalThis.__log;

  class HostError extends Error {
    constructor(error) {
      super(error.reason ?? error.kind);
      this.name = "HostError";
      Object.assign(this, error);
      this.host = error;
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
      }));
      const { error, ...response } = JSON.parse(meta);
      if (error) throw new HostError(error);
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

  /** For the code of sections: what the tracker itself shows. */
  const question = async (what) => {
    const [error, answer] = await ask(JSON.stringify(what));
    if (error) throw new HostError(JSON.parse(error));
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
    const entry = { value, expires: Date.now() + seconds * 1000 };
    memory.set(key, entry);
    value.catch(() => memory.get(key) === entry && memory.delete(key));
    return value;
  };

  const text = (args) => args.map((a) => (typeof a === "string" ? a : JSON.stringify(a))).join(" ");
  globalThis.console = Object.freeze({
    log: (...args) => log(text(args)),
    warn: (...args) => log("warning: " + text(args)),
    error: (...args) => log("error: " + text(args)),
  });

  globalThis.__call = async (plugin, path, args, environment) => {
    try {
      const ctx = Object.freeze({ ...JSON.parse(environment), http, memo, ...(tracker && { tracker }) });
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
      if (e?.host) return JSON.stringify({ error: e.host });
      log(`error in ${path}: ${e}\n${e?.stack ?? ""}`);
      return JSON.stringify({ error: { kind: "plugin", reason: String(e?.message ?? e) } });
    }
  };
})();
