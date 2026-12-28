#if canImport(JavaBridge)
/// The scripts that make a hidden page look like Android's from inside.
extension SourceWebPage {
    /// The extension's objects. Android's functions answer at once, and `prompt` is the one way to make a script wait here.
    static func scriptForObjects(_ all: [String: [String: Bool]]) -> String {
        """
        (() => {
            const ears = webkit.messageHandlers.vendetta, post = ears.postMessage.bind(ears), ask = window.prompt.bind(window);
            for (const [object, functions] of Object.entries(\(json(all)))) {
                const made = {};
                for (const [name, answers] of Object.entries(functions)) {
                    made[name] = (...values) => {
                        const call = { object, function: name, values: values.map((value) => value === undefined ? null : value) };
                        if (answers) return JSON.parse(ask('vendetta:' + JSON.stringify(call)) || 'null');
                        post(call);
                    };
                }
                window[object] = made;
            }
        })();
        """
    }

    /// Android asks an extension about everything a page loads. WebKit has no such thing, so `fetch` asks from inside,
    /// and the rest is only told afterwards.
    static let requests = """
    (() => {
        const ears = webkit.messageHandlers.vendetta, post = ears.postMessage.bind(ears);
        const asks = webkit.messageHandlers.vendettaAsk, ask = asks.postMessage.bind(asks);
        const full = (url) => new URL(url, document.baseURI).href;
        const plain = window.fetch;
        window.fetch = async function (input, init) {
            let answer = null;
            try {
                const isRequest = input instanceof Request;
                const headers = new Headers(init?.headers ?? (isRequest ? input.headers : undefined));
                if (!headers.has('Accept')) headers.set('Accept', '*/*');
                const method = (init?.method ?? (isRequest ? input.method : 'GET')).toUpperCase();
                answer = await ask({ url: full(isRequest ? input.url : input), method, headers: Object.fromEntries(headers) });
            } catch (e) {}
            if (!answer) return plain.apply(this, arguments);
            if (!answer.status) throw new TypeError('Load failed');
            const body = Uint8Array.from(atob(answer.body), (letter) => letter.charCodeAt(0));
            const isEmpty = [204, 205, 304].includes(answer.status);
            return new Response(isEmpty ? null : body, { status: answer.status, headers: { ...answer.headers, 'Content-Type': answer.type } });
        };
        const { open, send, setRequestHeader } = XMLHttpRequest.prototype;
        const sent = new WeakMap();
        XMLHttpRequest.prototype.open = function (method, url) {
            try { sent.set(this, { url: full(url), method: method.toUpperCase(), headers: { Accept: '*/*' } }); } catch (e) {}
            return open.apply(this, arguments);
        };
        XMLHttpRequest.prototype.setRequestHeader = function (name, value) {
            const request = sent.get(this);
            if (request) request.headers[name] = String(value);
            return setRequestHeader.apply(this, arguments);
        };
        XMLHttpRequest.prototype.send = function () {
            const request = sent.get(this);
            if (request) post({ requests: [request] });
            return send.apply(this, arguments);
        };
        new PerformanceObserver((list) => {
            const requests = list.getEntries()
                .filter(({ name, initiatorType }) => !['fetch', 'xmlhttprequest', 'beacon'].includes(initiatorType) && name.startsWith('http'))
                .map(({ name, initiatorType }) => ({ url: name, method: 'GET', headers: { Accept: initiatorType === 'img' ? 'image/webp,image/*,*/*;q=0.8' : '*/*' } }));
            if (requests.length) post({ requests });
        }).observe({ type: 'resource', buffered: true });
    })();
    """
}
#endif
