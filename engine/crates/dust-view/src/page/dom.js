// What a page offers its scripts. `$` has the functions written in Rust, which know nodes by
// their numbers; everything that can do without them is here. Pages may change every object
// they can reach, so this file keeps what it needs for itself.
(function ($) {
'use strict';
const G = globalThis;
const { keys, defineProperty, setPrototypeOf, getPrototypeOf, assign } = Object;
const { isArray } = Array;
const str = (v) => `${v}`;
const lower = (v) => str(v).toLowerCase();
const upper = (v) => v.toUpperCase();
const { max, min } = Math;

function hide(o, values) {
    for (const k of Reflect.ownKeys(values)) {
        const d = Object.getOwnPropertyDescriptor(values, k);
        d.enumerable = false;
        defineProperty(o, k, d);
    }
}
function expose(values) { hide(G, values); }

class DOMException extends Error {
    #name;
    constructor(message = '', name = 'Error') {
        super(message);
        this.#name = str(name);
    }
    get name() { return this.#name; }
    get code() { return { IndexSizeError: 1, HierarchyRequestError: 3, WrongDocumentError: 4, InvalidCharacterError: 5, NotFoundError: 8, NotSupportedError: 9, InvalidStateError: 11, SyntaxError: 12, SecurityError: 18, NetworkError: 19, AbortError: 20, QuotaExceededError: 22, TimeoutError: 23, DataCloneError: 25 }[this.#name] || 0; }
}
const fail = (name, message) => { throw new DOMException(message, name); };

// Events

let now = () => $.now();
/// Whether there are shadow trees. Without any, much is simpler.
let shadows = false;
const path = (target, type, composed) => {
    const out = [];
    if (shadows && target instanceof Node) {
        const top = composed ? -1 : $.root(idOf(target));
        for (let id = idOf(target); id >= 0; id = id === top ? -1 : $.around(id)) out.push(wrap(id));
    } else for (let t = target; t; t = t instanceof Node ? t.parentNode : null) out.push(t);
    if (out[out.length - 1] === document && type !== 'load') out.push(G);
    return out;
};
/// What `n` is for someone at `at`: something in a shadow tree that `at` is not in is the host.
const seenFrom = (n, at) => {
    if (!shadows || !(n instanceof Node)) return n;
    for (;;) {
        const root = $.root(idOf(n)), host = $.host(root);
        if (host < 0 || at instanceof Node && $.holds(root, idOf(at))) return n;
        n = wrap(host);
    }
};
let trusted = false;
class Event {
    #type; #bubbles; #cancelable; #composed; #target = null; #current = null; #phase = 0; #stop = 0; #prevented = false; #path = []; #time; #trusted = trusted; #passive = false;
    constructor(type, init) {
        if (arguments.length === 0) throw new TypeError("Failed to construct 'Event': 1 argument required, but only 0 present.");
        init = Object(init);
        this.#type = str(type);
        this.#bubbles = !!init.bubbles;
        this.#cancelable = !!init.cancelable;
        this.#composed = !!init.composed;
        this.#time = now();
    }
    get type() { return this.#type; }
    get bubbles() { return this.#bubbles; }
    get cancelable() { return this.#cancelable; }
    get composed() { return this.#composed; }
    get target() { return this.#target; }
    get srcElement() { return this.#target; }
    get currentTarget() { return this.#current; }
    get eventPhase() { return this.#phase; }
    get defaultPrevented() { return this.#prevented; }
    get returnValue() { return !this.#prevented; }
    set returnValue(v) { if (!v) this.preventDefault(); }
    get cancelBubble() { return this.#stop > 0; }
    set cancelBubble(v) { if (v) this.stopPropagation(); }
    get isTrusted() { return this.#trusted; }
    get timeStamp() { return this.#time; }
    composedPath() {
        if (!shadows || !this.#current) return this.#path.slice();
        // Closed trees are only there for those inside.
        const at = this.#current instanceof Node ? idOf(this.#current) : -1;
        return this.#path.filter((n) => {
            if (!(n instanceof Node)) return true;
            for (let host = idOf(n); host >= 0;) {
                const root = $.root(host);
                host = $.host(root);
                if (host >= 0 && $.isClosed(root) && !(at >= 0 && $.holds(root, at))) return false;
            }
            return true;
        });
    }
    preventDefault() { if (this.#cancelable && !this.#passive) this.#prevented = true; }
    stopPropagation() { this.#stop = max(this.#stop, 1); }
    stopImmediatePropagation() { this.#stop = 2; }
    initEvent(type, bubbles, cancelable) {
        this.#type = str(type);
        this.#bubbles = !!bubbles;
        this.#cancelable = !!cancelable;
    }
    static send(e, target, own) {
        e.#target = target;
        e.#path = own || path(target, e.#type, e.#composed);
        e.#stop = 0;
        const all = e.#path;
        // Outside of a shadow tree, everything in it looks like its host.
        const related = e.relatedTarget;
        let targets = null, relatives = null;
        if (shadows && !own && target instanceof Node) {
            targets = all.map((t) => seenFrom(target, t));
            if (related instanceof Node) {
                relatives = all.map((t) => seenFrom(related, t));
                const same = target === related ? -1 : targets.findIndex((t, i) => t === relatives[i]);
                if (same >= 0) all.length = same;
            }
        }
        const own_target = (i) => targets ? targets[i] === all[i] : i === 0;
        const at = (i, phase) => {
            if (e.#stop) return;
            const t = all[i];
            if (targets) e.#target = targets[i];
            if (relatives) defineProperty(e, 'relatedTarget', { value: relatives[i] });
            const list = listeners.get(t);
            const known = list && list[e.#type];
            e.#current = t;
            e.#phase = own_target(i) ? 2 : phase;
            if (known) for (const l of known.slice()) {
                if (l.capture !== (phase === 1) || l.gone) continue;
                if (l.once) t.removeEventListener(e.#type, l.f, l.capture);
                e.#passive = l.passive;
                guard(() => typeof l.f === 'function' ? l.f.call(t, e) : l.f.handleEvent(e));
                e.#passive = false;
                if (e.#stop === 2) return;
            }
            if (phase !== 1) {
                const f = handler(t, e.#type);
                if (f) guard(() => {
                    const r = e.#type === 'error' && t === G && e instanceof ErrorEvent ? f.call(t, e.message, e.filename, e.lineno, e.colno, e.error) === true ? false : undefined : f.call(t, e);
                    if (r === false) e.preventDefault();
                });
            }
        };
        for (let i = all.length - 1; i >= 0; i--) at(i, 1);
        for (let i = 0; i < all.length && (e.#bubbles || targets || i === 0); i++) if (e.#bubbles || own_target(i)) at(i, 3);
        if (targets) e.#target = seenFrom(target, document), e.#path = [];
        if (relatives) defineProperty(e, 'relatedTarget', { value: seenFrom(related, document) });
        e.#current = null;
        e.#phase = 0;
        return !e.#prevented;
    }
}
const send = Event.send;
delete Event.send;
for (const [k, v] of [['NONE', 0], ['CAPTURING_PHASE', 1], ['AT_TARGET', 2], ['BUBBLING_PHASE', 3]]) hide(Event, { [k]: v }), hide(Event.prototype, { [k]: v });

function eventKind(name, Base, fields) {
    const names = keys(fields);
    const C = { [name]: class extends Base {
        constructor(type, init) {
            super(type, init);
            init = Object(init);
            for (const k of names) {
                const v = init[k];
                defineProperty(this, k, { __proto__: null, value: v === undefined ? fields[k] : v, enumerable: true, configurable: true, writable: true });
            }
        }
    } }[name];
    expose({ [name]: C });
    return C;
}
const UIEvent = eventKind('UIEvent', Event, { view: G, detail: 0, which: 0 });
const CustomEvent = eventKind('CustomEvent', Event, { detail: null });
hide(CustomEvent.prototype, { initCustomEvent(type, b, c, detail) { this.initEvent(type, b, c); this.detail = detail; } });
const MouseEvent = eventKind('MouseEvent', UIEvent, { screenX: 0, screenY: 0, clientX: 0, clientY: 0, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, button: 0, buttons: 0, relatedTarget: null, movementX: 0, movementY: 0 });
const near = (e) => e.target instanceof Element ? e.target.getBoundingClientRect() : { left: 0, top: 0 };
hide(MouseEvent.prototype, {
    get x() { return this.clientX; }, get y() { return this.clientY; },
    get pageX() { return this.clientX + G.scrollX; }, get pageY() { return this.clientY + G.scrollY; },
    get offsetX() { return this.clientX - near(this).left; }, get offsetY() { return this.clientY - near(this).top; },
    get layerX() { return this.offsetX; }, get layerY() { return this.offsetY; },
    getModifierState(k) { return !!this[lower(k).replace('control', 'ctrl') + 'Key']; },
});
const PointerEvent = eventKind('PointerEvent', MouseEvent, { pointerId: 0, width: 1, height: 1, pressure: 0, tiltX: 0, tiltY: 0, pointerType: '', isPrimary: false });
hide(PointerEvent.prototype, { getCoalescedEvents() { return []; } });
const WheelEvent = eventKind('WheelEvent', MouseEvent, { deltaX: 0, deltaY: 0, deltaZ: 0, deltaMode: 0 });
hide(WheelEvent, { DOM_DELTA_PIXEL: 0, DOM_DELTA_LINE: 1, DOM_DELTA_PAGE: 2 });
const KeyboardEvent = eventKind('KeyboardEvent', UIEvent, { key: '', code: '', location: 0, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, repeat: false, isComposing: false, keyCode: 0, charCode: 0 });
hide(KeyboardEvent.prototype, { getModifierState: MouseEvent.prototype.getModifierState });
const InputEvent = eventKind('InputEvent', UIEvent, { data: null, inputType: '', isComposing: false, dataTransfer: null });
const FocusEvent = eventKind('FocusEvent', UIEvent, { relatedTarget: null });
eventKind('CompositionEvent', UIEvent, { data: '' });
const SubmitEvent = eventKind('SubmitEvent', Event, { submitter: null });
const MessageEvent = eventKind('MessageEvent', Event, { data: null, origin: '', lastEventId: '', source: null, ports: [] });
const ErrorEvent = eventKind('ErrorEvent', Event, { message: '', filename: '', lineno: 0, colno: 0, error: null });
const PromiseRejectionEvent = eventKind('PromiseRejectionEvent', Event, { promise: null, reason: undefined });
const PopStateEvent = eventKind('PopStateEvent', Event, { state: null });
const ToggleEvent = eventKind('ToggleEvent', Event, { oldState: '', newState: '' });
const HashChangeEvent = eventKind('HashChangeEvent', Event, { oldURL: '', newURL: '' });
const ProgressEvent = eventKind('ProgressEvent', Event, { lengthComputable: false, loaded: 0, total: 0 });
eventKind('PageTransitionEvent', Event, { persisted: false });
eventKind('StorageEvent', Event, { key: null, oldValue: null, newValue: null, url: '', storageArea: null });
eventKind('AnimationEvent', Event, { animationName: '', elapsedTime: 0, pseudoElement: '' });
eventKind('TransitionEvent', Event, { propertyName: '', elapsedTime: 0, pseudoElement: '' });
eventKind('ClipboardEvent', Event, { clipboardData: null });
eventKind('DragEvent', MouseEvent, { dataTransfer: null });
eventKind('BeforeUnloadEvent', Event, {});
const MediaQueryListEvent = eventKind('MediaQueryListEvent', Event, { media: '', matches: false });

const listeners = new WeakMap();
const handlers = new WeakMap();
const used = new Set();
class EventTarget {
    addEventListener(type, f, o) {
        if (f == null) return;
        const t = this || G;
        type = str(type);
        const capture = typeof o === 'object' && o ? !!o.capture : !!o;
        o = Object(o);
        if (o.signal && o.signal.aborted) return;
        let all = listeners.get(t);
        if (!all) listeners.set(t, all = { __proto__: null });
        const list = all[type] || (all[type] = []);
        if (list.some((l) => l.f === f && l.capture === capture)) return;
        used.add(type);
        list.push({ f, capture, once: !!o.once, passive: !!o.passive, gone: false });
        if (o.signal) o.signal.addEventListener('abort', () => t.removeEventListener(type, f, capture));
    }
    removeEventListener(type, f, o) {
        const all = listeners.get(this || G), list = all && all[type];
        if (!list) return;
        const capture = typeof o === 'object' && o ? !!o.capture : !!o;
        const i = list.findIndex((l) => l.f === f && l.capture === capture);
        if (i >= 0) list[i].gone = true, list.splice(i, 1);
    }
    dispatchEvent(e) {
        if (!(e instanceof Event)) throw new TypeError("Failed to execute 'dispatchEvent' on 'EventTarget': parameter 1 is not of type 'Event'.");
        const t = this || G;
        if (e.type === 'click' && t instanceof Element) return press(t, e);
        return send(e, t);
    }
}
const fire = (t, type, init, C) => {
    const before = trusted;
    trusted = true;
    let e;
    try { e = new (C || Event)(type, init); } finally { trusted = before; }
    return send(e, t);
};
const bubbling = { bubbles: true }, cancelable = { bubbles: true, cancelable: true };

/// Runs something of the page; its errors are told, and stop nothing here.
function guard(f) {
    try { return f(); } catch (e) { report(e); }
}
let reporting = false;
function report(error) {
    const [text, file, line] = $.describe(error);
    if (!reporting) {
        reporting = true;
        try {
            if (!fire(G, 'error', { cancelable: true, message: 'Uncaught ' + text.split('\n')[0], filename: file, lineno: line, error }, ErrorEvent)) return;
        } finally { reporting = false; }
    }
    $.log('error', 'Uncaught ' + text);
}

// `onclick` and its like, as properties and as attributes
const forWindow = new Set(['blur', 'error', 'focus', 'load', 'resize', 'scroll', 'hashchange', 'message', 'offline', 'online', 'pagehide', 'pageshow', 'popstate', 'storage', 'unload', 'beforeunload', 'afterprint', 'beforeprint', 'languagechange', 'messageerror', 'rejectionhandled', 'unhandledrejection']);
function handler(t, type) {
    const own = handlers.get(t);
    if (own && type in own) return own[type];
    let element = t;
    if (t === G) {
        element = document.body;
        if (!element || !forWindow.has(type)) return null;
    } else if (!(t instanceof Element) || t === document.body && forWindow.has(type)) return null;
    const code = $.attr(idOf(element), 'on' + type);
    if (code === null) return null;
    let f = null;
    guard(() => {
        const args = t === G && type === 'error' ? ['event', 'source', 'lineno', 'colno', 'error'] : ['event'];
        const form = element.form;
        // The names of the element, its form and the document mean something in there.
        f = form ? Function('$d', '$f', '$e', `with($d)with($f)with($e){return function(${args}){${code}\n}}`)(document, form, element) : Function('$d', '$e', `with($d)with($e){return function(${args}){${code}\n}}`)(document, element);
    });
    set(t, type, f);
    return f;
}
function set(t, type, f) {
    let own = handlers.get(t);
    if (!own) handlers.set(t, own = { __proto__: null });
    own[type] = typeof f === 'function' ? f : null;
    if (f) used.add(type);
}
function onEvents(proto, names) {
    for (const type of names.split(' ')) defineProperty(proto, 'on' + type, {
        get() { const t = this || G; return t === document.body && forWindow.has(type) ? handler(G, type) : handler(t, type); },
        set(f) { const t = this || G; set(t === document.body && forWindow.has(type) ? G : t, type, f); },
        enumerable: true, configurable: true,
    });
}
const everywhere = 'abort animationcancel animationend animationiteration animationstart auxclick beforeinput blur cancel canplay canplaythrough change click close contextmenu cuechange dblclick drag dragend dragenter dragleave dragover dragstart drop durationchange emptied ended error focus formdata gotpointercapture input invalid keydown keypress keyup load loadeddata loadedmetadata loadstart lostpointercapture mousedown mouseenter mouseleave mousemove mouseout mouseover mouseup pause play playing pointercancel pointerdown pointerenter pointerleave pointermove pointerout pointerover pointerup progress ratechange reset resize scroll scrollend securitypolicyviolation seeked seeking select selectionchange selectstart slotchange stalled submit suspend timeupdate toggle transitioncancel transitionend transitionrun transitionstart volumechange waiting wheel';

// Nodes

const nodes = [];
let making = -1;
const wrap = (id) => id < 0 ? null : nodes[id] || wrapper(id);
const wrapAll = (ids) => { for (let i = 0; i < ids.length; i++) ids[i] = wrap(ids[i]); return ids; };
let idOf;

class Node extends EventTarget {
    #id;
    constructor() {
        super();
        if (making < 0) throw new TypeError('Illegal constructor');
        this.#id = making;
        nodes[making] = this;
        making = -1;
    }
    static { idOf = (n) => n.#id; }
    get nodeType() { return $.type(this.#id); }
    get nodeName() { return '#node'; }
    get nodeValue() { return null; }
    set nodeValue(v) {}
    get ownerDocument() { return document; }
    get parentNode() { return wrap($.parent(this.#id)); }
    get parentElement() { const p = this.parentNode; return p instanceof Element ? p : null; }
    get childNodes() { return live(this, 'childNodes', NodeList, () => $.children(this.#id)); }
    get firstChild() { return wrap($.child(this.#id, 0)); }
    get lastChild() { return wrap($.child(this.#id, -1)); }
    get nextSibling() { return wrap($.sibling(this.#id, 1, false)); }
    get previousSibling() { return wrap($.sibling(this.#id, -1, false)); }
    get isConnected() { return $.attached(this.#id); }
    get baseURI() { return $.base(); }
    get textContent() { return $.textContent(this.#id); }
    set textContent(v) { replaceAll(this, v == null || v === '' ? [] : [$.createText(str(v))]); }
    hasChildNodes() { return $.child(this.#id, 0) >= 0; }
    getRootNode(o) { let n = this; for (let p; (p = n.parentNode || o && o.composed && n instanceof ShadowRoot && n.host); ) n = p; return n; }
    contains(n) { return n != null && $.contains(this.#id, idOf(n)); }
    isSameNode(n) { return this === n; }
    isEqualNode(n) { return n != null && ($.outer(this.#id) === $.outer(idOf(n))) && this.nodeType === n.nodeType; }
    compareDocumentPosition(n) {
        if (n === this) return 0;
        const other = idOf(n);
        if (this.contains(n)) return 20;
        if (n.contains(this)) return 10;
        const order = $.compare(this.#id, other);
        return order === 0 ? 37 : order < 0 ? 4 : 2;
    }
    appendChild(n) { return insert(this, n, null); }
    insertBefore(n, before) { return insert(this, n, before === undefined ? null : before); }
    removeChild(n) {
        if (!(n instanceof Node) || $.parent(idOf(n)) !== this.#id) fail('NotFoundError', "Failed to execute 'removeChild' on 'Node': The node to be removed is not a child of this node.");
        remove(n);
        return n;
    }
    replaceChild(n, old) {
        if (!(old instanceof Node) || $.parent(idOf(old)) !== this.#id) fail('NotFoundError', "Failed to execute 'replaceChild' on 'Node': The node to be replaced is not a child of this node.");
        if (n === old) return old;
        const next = old.nextSibling === n ? n.nextSibling : old.nextSibling;
        remove(old);
        insert(this, n, next);
        return old;
    }
    cloneNode(deep) { const n = wrap($.copy(this.#id, !!deep)); if (registry.size && !$.inert(this.#id)) awaken(n); return n; }
    normalize() {
        for (let n = this.firstChild, next; n; n = next) {
            next = n.nextSibling;
            if (n.nodeType === 3) {
                while (next && next.nodeType === 3) n.data += next.data, remove(next), next = n.nextSibling;
                if (n.data === '') remove(n);
            } else n.normalize();
        }
    }
}
const kinds = { ELEMENT_NODE: 1, ATTRIBUTE_NODE: 2, TEXT_NODE: 3, CDATA_SECTION_NODE: 4, PROCESSING_INSTRUCTION_NODE: 7, COMMENT_NODE: 8, DOCUMENT_NODE: 9, DOCUMENT_TYPE_NODE: 10, DOCUMENT_FRAGMENT_NODE: 11, DOCUMENT_POSITION_DISCONNECTED: 1, DOCUMENT_POSITION_PRECEDING: 2, DOCUMENT_POSITION_FOLLOWING: 4, DOCUMENT_POSITION_CONTAINS: 8, DOCUMENT_POSITION_CONTAINED_BY: 16, DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC: 32 };
hide(Node, kinds);
hide(Node.prototype, kinds);

function create(id, C) {
    making = id;
    try { return new C(); } finally { making = -1; }
}
function make(id) {
    switch ($.type(id)) {
        case 1: return create(id, classOf(id));
        case 3: return create(id, Text);
        case 8: return create(id, Comment);
        case 9: return create(id, HTMLDocument);
        case 10: return create(id, DocumentType);
        default: return create(id, $.host(id) >= 0 ? ShadowRoot : DocumentFragment);
    }
}
const wrapper = (id) => {
    const e = make(id);
    // The fields of a form can be found by their names, unless a form has something by that name.
    if (e instanceof HTMLFormElement) setPrototypeOf(e, new Proxy(Object.create(getPrototypeOf(e)), {
        __proto__: null,
        get(t, k, r) {
            const v = Reflect.get(t, k, r);
            return v !== undefined || typeof k !== 'string' || r !== e || k === '' ? v : (k >>> 0 == k ? e.elements[k] : e.elements.namedItem(k)) || undefined;
        },
        has: (t, k) => k in t || typeof k === 'string' && !!e.elements.namedItem(k),
    }));
    return e;
};

// Changing the tree

const observers = [];
function note(target, type, make) {
    if (observers.length === 0) return;
    for (const o of observers) o.note(target, type, make);
}
/// Slots tell when they show something else.
let slotsWait = false;
function slotsMoved() {
    if (!shadows || slotsWait) return;
    slotsWait = true;
    queueMicrotask(() => {
        slotsWait = false;
        for (const id of $.changedSlots()) if ($.host($.root(id)) >= 0) fire(wrap(id), 'slotchange', bubbling);
    });
}
const tellForm = (e) => { if (Object(e.constructor).formAssociated && e.formAssociatedCallback) { const f = wrap($.formOf(idOf(e))); if (f) guard(() => e.formAssociatedCallback(f)); } };
// What custom elements are yet to be told, for each in the order it happened. A change to the
// page first lists everybody it concerns (in `due`), and then tells them. Whoever is changed again
// before its turn hears of both at once: that it came, then that it went.
const news = new WeakMap();
function tellLater(due, e, f) {
    const list = news.get(e);
    if (list) list.push(f); else news.set(e, [f]);
    due.push(e);
}
function deliver(due) {
    for (const e of due) {
        const list = news.get(e);
        while (list.length) list.shift()();
    }
}
const came = (e) => () => { if (e.connectedCallback) guard(() => e.connectedCallback()); tellForm(e); };
const went = (e) => () => { if (e.disconnectedCallback) guard(() => e.disconnectedCallback()); };
/// Custom elements in a part of the tree are to learn that they came or went.
function tell(due, n, here) {
    if (registry.size === 0) return;
    for (const id of $.custom(idOf(n))) {
        if (!registry.has($.name(id))) continue;
        const e = wrap(id);
        if (upgraded.has(e)) tellLater(due, e, here ? came(e) : went(e));
        else if (here) tellLater(due, e, () => upgrade(e));
    }
}
/// Custom elements in a part of the tree are to come to life, in the page or not.
function wake(due, n) {
    if (registry.size) for (const id of $.custom(idOf(n))) {
        if (!registry.has($.name(id))) continue;
        const e = wrap(id);
        if (!upgraded.has(e)) tellLater(due, e, () => upgrade(e));
    }
}
function awaken(n) { const due = []; wake(due, n); deliver(due); return n; }
function insert(parent, n, before) {
    if (!(n instanceof Node)) throw new TypeError("Failed to execute 'appendChild' on 'Node': parameter 1 is not of type 'Node'.");
    const to = idOf(parent);
    if (before !== null && (!(before instanceof Node) || $.parent(idOf(before)) !== to)) fail('NotFoundError', "Failed to execute 'insertBefore' on 'Node': The node before which the new node is to be inserted is not a child of this node.");
    if (n === before) before = n.nextSibling;
    if (n.contains(parent) || shadows && $.holds(idOf(n), to) || n instanceof Document) fail('HierarchyRequestError', 'The new child element contains the parent.');
    if (parent.nodeType === 3 || parent.nodeType === 8) fail('HierarchyRequestError', 'This node type does not support this method.');
    const list = n instanceof DocumentFragment ? [...n.childNodes] : [n];
    const due = [];
    if (n === list[0] && n.parentNode) remove(n, due);
    const place = before === null ? -1 : idOf(before);
    const previous = observers.length ? before === null ? parent.lastChild : before.previousSibling : null;
    for (const c of list) $.insert(to, idOf(c), place);
    slotsMoved();
    if (list.length) note(parent, 'childList', () => ({ addedNodes: list, removedNodes: [], previousSibling: previous, nextSibling: before }));
    if ($.attached(to)) {
        for (const c of list) {
            if (c.nodeType !== 1) continue;
            tell(due, c, true);
            $.scripts(idOf(c));
        }
    }
    deliver(due);
    return n;
}
function remove(n, due) {
    const parent = n.parentNode;
    if (!parent) return;
    const was = registry.size && n.isConnected;
    const [previous, next] = observers.length ? [n.previousSibling, n.nextSibling] : [null, null];
    $.detach(idOf(n));
    slotsMoved();
    note(parent, 'childList', () => ({ addedNodes: [], removedNodes: [n], previousSibling: previous, nextSibling: next }));
    if (!was) return;
    const all = due || [];
    tell(all, n, false);
    if (!due) deliver(all);
}
/// Puts new nodes in the place of all children, as one change.
function replaceAll(parent, ids) {
    const to = idOf(parent), old = $.children(to);
    const watched = observers.length || registry.size;
    const gone = watched ? wrapAll(old) : null;
    const was = registry.size && $.attached(to);
    $.clear(to);
    for (const id of ids) $.insert(to, id, -1);
    slotsMoved();
    if (!watched) return;
    const due = [];
    if (registry.size && !$.inert(to)) for (const id of ids) wake(due, wrap(id));
    if (gone.length || ids.length) note(parent, 'childList', () => ({ addedNodes: wrapAll(ids.slice()), removedNodes: gone, previousSibling: null, nextSibling: null }));
    if (was) {
        for (const n of gone) tell(due, n, false);
        for (const id of ids) tell(due, wrap(id), true);
    }
    deliver(due);
}
function gather(items) {
    if (items.length === 1 && items[0] instanceof Node) return items[0];
    const f = document.createDocumentFragment();
    for (const i of items) f.appendChild(i instanceof Node ? i : document.createTextNode(str(i)));
    return f;
}

// Lists. Live ones look again whenever the tree has changed.

const lists = new WeakMap();
const listNames = (C) => C === HTMLCollection || C === HTMLFormControlsCollection || C === HTMLOptionsCollection;
function live(owner, name, C, find) {
    let all = lists.get(owner);
    if (!all) lists.set(owner, all = { __proto__: null });
    return all[name] || (all[name] = listOf(C, find));
}
function listOf(C, find) {
    let version = -1, items = [];
    const get = () => {
        const v = $.version();
        if (v !== version) version = v, items = wrapAll(find());
        return items;
    };
    return proxyOf(C, get);
}
function proxyOf(C, get) {
    const base = Object.create(C.prototype);
    sources.set(base, get);
    const index = (k) => typeof k === 'string' && k !== '' && k >>> 0 == k ? k >>> 0 : -1;
    const named = listNames(C);
    const proxy = new Proxy(base, {
        __proto__: null,
        get(t, k, r) {
            if (k === 'length') return get().length;
            const i = index(k);
            if (i >= 0) return get()[i];
            const v = Reflect.get(t, k, r);
            return v === undefined && named && typeof k === 'string' ? byName(get(), k) || undefined : v;
        },
        has(t, k) { const i = index(k); return i >= 0 ? i < get().length : Reflect.has(t, k) || named && typeof k === 'string' && !!byName(get(), k); },
        ownKeys(t) { return [...get().keys()].map(str).concat(Reflect.ownKeys(t)); },
        getOwnPropertyDescriptor(t, k) {
            const i = index(k);
            if (i >= 0) return i < get().length ? { value: get()[i], enumerable: true, configurable: true, writable: false } : undefined;
            return Reflect.getOwnPropertyDescriptor(t, k);
        },
        set(t, k, v) {
            if (C === HTMLOptionsCollection && k === 'length') { for (const o of get().slice(v >>> 0)) remove(o); return true; }
            return index(k) >= 0 ? false : Reflect.defineProperty(t, k, { value: v, writable: true, enumerable: true, configurable: true });
        },
    });
    sources.set(proxy, get);
    return proxy;
}
const sources = new WeakMap();
const itemsOf = (l) => sources.get(l)();
const byName = (items, name) => name === '' ? null : items.find((e) => $.attr(idOf(e), 'id') === name || $.attr(idOf(e), 'name') === name) || null;
class NodeList {
    get length() { return itemsOf(this).length; }
    item(i) { return itemsOf(this)[i >>> 0] || null; }
    forEach(f, t) { itemsOf(this).slice().forEach((v, i) => f.call(t, v, i, this)); }
    entries() { return itemsOf(this).entries(); }
    keys() { return itemsOf(this).keys(); }
    values() { return itemsOf(this).values(); }
    *[Symbol.iterator]() { for (let i = 0; i < itemsOf(this).length; i++) yield itemsOf(this)[i]; }
}
class HTMLCollection {
    get length() { return itemsOf(this).length; }
    item(i) { return itemsOf(this)[i >>> 0] || null; }
    namedItem(name) { return byName(itemsOf(this), str(name)); }
    *[Symbol.iterator]() { for (let i = 0; i < itemsOf(this).length; i++) yield itemsOf(this)[i]; }
}
class RadioNodeList extends NodeList {
    get value() { const on = itemsOf(this).find((e) => e.checked); return on ? on.value : ''; }
    set value(v) { for (const e of itemsOf(this)) if (e.value === str(v)) e.checked = true; }
}
class HTMLFormControlsCollection extends HTMLCollection {
    namedItem(name) {
        const all = itemsOf(this).filter((e) => e.id === name || e.name === name);
        return all.length > 1 ? fixed(all, RadioNodeList) : all[0] || null;
    }
}
class HTMLOptionsCollection extends HTMLCollection {
    get selectedIndex() { return itemsOf(this).findIndex((o) => o.selected); }
    set selectedIndex(i) { itemsOf(this).forEach((o, k) => { if (k === i) o.selected = true; }); }
    add(o, before) { const s = this[0] && this[0].closest('select'); if (s) s.add(o, before); }
    remove(i) { const o = this[i]; if (o) remove(o); }
}
const fixed = (items, C) => proxyOf(C || NodeList, () => items);

// What several kinds of nodes can do

function query(n, selector, all) {
    const found = $.query(idOf(n), str(selector), all);
    if (found === null) fail('SyntaxError', `'${selector}' is not a valid selector.`);
    return found;
}
const parentNode = {
    get children() { return live(this, 'children', HTMLCollection, () => $.elements(idOf(this))); },
    get childElementCount() { return $.elements(idOf(this)).length; },
    get firstElementChild() { return wrap($.elementChild(idOf(this), 1)); },
    get lastElementChild() { return wrap($.elementChild(idOf(this), -1)); },
    querySelector(s) { const f = query(this, s, false); return f.length ? wrap(f[0]) : null; },
    querySelectorAll(s) { return fixed(wrapAll(query(this, s, true))); },
    append(...items) { insert(this, gather(items), null); },
    prepend(...items) { insert(this, gather(items), this.firstChild); },
    replaceChildren(...items) { const n = gather(items); replaceAll(this, []); insert(this, n, null); },
};
const childNode = {
    remove() { remove(this); },
    before(...items) { const p = this.parentNode; if (p) insert(p, gather(items), this); },
    after(...items) { const p = this.parentNode; if (p) { const n = gather(items); insert(p, n, this.nextSibling); } },
    replaceWith(...items) {
        const p = this.parentNode;
        if (!p) return;
        const n = gather(items);
        const next = this.nextSibling;
        if (this.parentNode === p) remove(this);
        insert(p, n, next);
    },
};
const siblings = {
    get nextElementSibling() { return wrap($.sibling(idOf(this), 1, true)); },
    get previousElementSibling() { return wrap($.sibling(idOf(this), -1, true)); },
};
const byTag = {
    getElementsByTagName(name) { name = lower(name); return live(this, 'tag ' + name, HTMLCollection, () => $.byTag(idOf(this), name)); },
    getElementsByTagNameNS(ns, name) { return this.getElementsByTagName(name); },
    getElementsByClassName(names) { names = str(names); return live(this, 'class ' + names, HTMLCollection, () => $.byClass(idOf(this), names)); },
};

class CharacterData extends Node {
    get data() { return $.text(idOf(this)); }
    set data(v) {
        const old = observers.length ? this.data : null;
        $.setText(idOf(this), v === null ? '' : str(v));
        note(this, 'characterData', () => ({ oldValue: old }));
    }
    get nodeValue() { return this.data; }
    set nodeValue(v) { this.data = v; }
    get textContent() { return this.data; }
    set textContent(v) { this.data = v; }
    get length() { return this.data.length; }
    substringData(at, count) { return this.data.substr(at, count); }
    appendData(s) { this.data += s; }
    insertData(at, s) { this.replaceData(at, 0, s); }
    deleteData(at, count) { this.replaceData(at, count, ''); }
    replaceData(at, count, s) { const d = this.data; if (at > d.length) fail('IndexSizeError', 'The offset is larger than the length.'); this.data = d.slice(0, at) + s + d.slice(at + count); }
}
hide(CharacterData.prototype, childNode);
hide(CharacterData.prototype, siblings);
class Text extends CharacterData {
    constructor(data = '') {
        if (making < 0) making = $.createText(str(data));
        super();
    }
    get nodeName() { return '#text'; }
    get wholeText() { return this.data; }
    splitText(at) {
        const rest = document.createTextNode(this.data.slice(at));
        this.data = this.data.slice(0, at);
        if (this.parentNode) insert(this.parentNode, rest, this.nextSibling);
        return rest;
    }
}
class Comment extends CharacterData {
    constructor(data = '') {
        if (making < 0) making = $.createComment(str(data));
        super();
    }
    get nodeName() { return '#comment'; }
}
class CDATASection extends Text { constructor() { if (making < 0) throw new TypeError('Illegal constructor'); super(); } }
class ProcessingInstruction extends CharacterData {}
class DocumentType extends Node {
    get name() { return $.text(idOf(this)); }
    get nodeName() { return this.name; }
    get publicId() { return ''; }
    get systemId() { return ''; }
}
hide(DocumentType.prototype, childNode);
class DocumentFragment extends Node {
    constructor() {
        if (making < 0) making = $.fragment();
        super();
    }
    get nodeName() { return '#document-fragment'; }
    getElementById(id) { return wrap($.byId(idOf(this), str(id))); }
}
hide(DocumentFragment.prototype, parentNode);

// Elements can have a tree of their own, which they show instead of their content.

/// Things that only the roots have to know.
const roots = new WeakMap();
const rootWith = (r) => { let d = roots.get(r); if (!d) roots.set(r, d = { delegates: false }); return d; };
class ShadowRoot extends DocumentFragment {
    constructor() { if (making < 0) throw new TypeError('Illegal constructor'); super(); }
    get host() { return wrap($.host(idOf(this))); }
    get mode() { return $.isClosed(idOf(this)) ? 'closed' : 'open'; }
    get delegatesFocus() { return rootWith(this).delegates; }
    get slotAssignment() { return $.isByHand(idOf(this)) ? 'manual' : 'named'; }
    get activeElement() { return ownOf(this, wrap($.focus())); }
    get styleSheets() { return sheetsIn(this); }
    get adoptedStyleSheets() { return adoptedOf(this); }
    set adoptedStyleSheets(v) { adopt(this, v); }
    get innerHTML() { return $.html(idOf(this)); }
    set innerHTML(v) { replaceAll(this, $.parse(v === null ? '' : str(v), 'div')); }
    getHTML() { return this.innerHTML; }
    setHTMLUnsafe(v) { replaceAll(this, declared($.parse(str(v), 'div'))); }
    elementFromPoint(x, y) { return seenFrom(wrap($.hit(+x, +y)), this); }
    elementsFromPoint(x, y) { return allAt(this, x, y); }
    getSelection() { return document.getSelection(); }
    cloneNode() { fail('NotSupportedError', 'ShadowRoot nodes are not clonable.'); }
}
/// What `e` is in this tree, if it is in it at all.
const ownOf = (root, e) => { e = e && seenFrom(e, root); return e && e.getRootNode() === root ? e : null; };
const allAt = (root, x, y) => { const out = []; for (let e = root.elementFromPoint(x, y); e; e = e.parentElement) out.push(e); return out; };
const sheetsIn = (root) => fixed([...root.querySelectorAll('style, link[rel~=stylesheet]')].map((e) => e.sheet).filter((s) => s), StyleSheetList);
/// Makes the shadow trees that are written in these new nodes.
const declared = (ids) => {
    const f = $.fragment();
    for (const id of ids) $.insert(f, id, -1);
    $.declare(f);
    shadows = shadows || $.hasShadows();
    return $.children(f);
};
const slotFor = { get assignedSlot() { const s = shadows ? wrap($.slotOf(idOf(this))) : null; return s && !$.isClosed($.root(idOf(s))) ? s : null; } };

// Elements

const attributeNames = (e) => { const a = $.attrs(idOf(e)), out = []; for (let i = 0; i < a.length; i += 2) out.push(a[i]); return out; };
const isHtml = (e) => !$.isForeign(idOf(e));
function setAttribute(e, name, value) {
    const id = idOf(e);
    const old = observers.length || registry.size ? $.attr(id, name) : null;
    if (value === null) $.removeAttr(id, name); else $.setAttr(id, name, value);
    if (name.startsWith('on')) { const own = handlers.get(e); if (own) delete own[name.slice(2)]; used.add(name.slice(2)); }
    if (name === 'slot' || name === 'name') slotsMoved();
    if (name === 'src' && value !== null && e instanceof HTMLMediaElement) attachMedia.load(e);
    note(e, 'attributes', () => ({ attributeName: name, attributeNamespace: null, oldValue: old }));
    if (registry.size && upgraded.has(e)) {
        const seen = upgraded.get(e);
        if (seen.includes(name) && e.attributeChangedCallback) {
            const due = [];
            tellLater(due, e, () => guard(() => e.attributeChangedCallback(name, old, value, null)));
            deliver(due);
        }
    }
}
class Attr {
    #element; #name; #value = '';
    constructor(element, name, value) { this.#element = element; this.#name = name; this.#value = value; }
    get name() { return this.#name; }
    get localName() { return this.#name.replace(/^.*:/, ''); }
    get nodeName() { return this.#name; }
    get nodeType() { return 2; }
    get namespaceURI() { return null; }
    get prefix() { return null; }
    get specified() { return true; }
    get ownerElement() { return this.#element; }
    get value() { return this.#element ? $.attr(idOf(this.#element), this.#name) ?? '' : this.#value; }
    set value(v) { if (this.#element) setAttribute(this.#element, this.#name, str(v)); else this.#value = str(v); }
    get nodeValue() { return this.value; }
    set nodeValue(v) { this.value = v; }
    get textContent() { return this.value; }
}
class NamedNodeMap {
    get length() { return itemsOf(this).length; }
    item(i) { return itemsOf(this)[i] || null; }
    getNamedItem(n) { return itemsOf(this).find((a) => a.name === n) || null; }
    setNamedItem(a) { return itemsOf(this).element.setAttributeNode(a); }
    removeNamedItem(n) { itemsOf(this).element.removeAttribute(n); }
    [Symbol.iterator]() { return itemsOf(this)[Symbol.iterator](); }
}
class DOMTokenList {
    #e; #name;
    constructor(e, name) { this.#e = e; this.#name = name; }
    static list(l) { return [...new Set(($.attr(idOf(l.#e), l.#name) || '').split(/[ \t\n\r\f]+/).filter((s) => s))]; }
    static write(l, all) { setAttribute(l.#e, l.#name, all.join(' ')); }
    static #check(t) {
        t = str(t);
        if (t === '') fail('SyntaxError', 'The token provided must not be empty.');
        if (/\s/.test(t)) fail('InvalidCharacterError', `The token provided ('${t}') contains HTML space characters, which are not valid in tokens.`);
        return t;
    }
    get length() { return tokens(this).length; }
    get value() { return $.attr(idOf(this.#e), this.#name) || ''; }
    set value(v) { setAttribute(this.#e, this.#name, str(v)); }
    item(i) { return tokens(this)[i] ?? null; }
    contains(t) { return tokens(this).includes(str(t)); }
    add(...list) {
        const all = tokens(this), before = all.length;
        for (const t of list) { const c = DOMTokenList.#check(t); if (!all.includes(c)) all.push(c); }
        if (all.length !== before) writeTokens(this, all);
    }
    remove(...list) {
        const gone = list.map((t) => DOMTokenList.#check(t)), all = tokens(this), rest = all.filter((t) => !gone.includes(t));
        if (rest.length !== all.length) writeTokens(this, rest);
    }
    toggle(t, force) {
        t = DOMTokenList.#check(t);
        const has = this.contains(t);
        if (force !== undefined ? !!force === has : false) return has;
        if (has) this.remove(t); else this.add(t);
        return !has;
    }
    replace(a, b) {
        const all = tokens(this), i = all.indexOf(DOMTokenList.#check(a));
        if (i < 0) return false;
        all[i] = DOMTokenList.#check(b);
        writeTokens(this, [...new Set(all)]);
        return true;
    }
    supports() { return true; }
    toString() { return this.value; }
    forEach(f, t) { tokens(this).forEach((v, i) => f.call(t, v, i, this)); }
    keys() { return tokens(this).keys(); }
    values() { return tokens(this).values(); }
    entries() { return tokens(this).entries(); }
    [Symbol.iterator]() { return tokens(this).values(); }
}
const tokens = DOMTokenList.list, writeTokens = DOMTokenList.write;
delete DOMTokenList.list;
delete DOMTokenList.write;
class DOMRectReadOnly {
    constructor(x = 0, y = 0, width = 0, height = 0) { this.x = x; this.y = y; this.width = width; this.height = height; }
    get left() { return min(this.x, this.x + this.width); }
    get top() { return min(this.y, this.y + this.height); }
    get right() { return max(this.x, this.x + this.width); }
    get bottom() { return max(this.y, this.y + this.height); }
    toJSON() { const { x, y, width, height, top, right, bottom, left } = this; return { x, y, width, height, top, right, bottom, left }; }
    static fromRect(r) { return new this(r.x, r.y, r.width, r.height); }
}
class DOMRect extends DOMRectReadOnly {}
const rectOf = (e) => { const r = $.rect(idOf(e)); return r ? new DOMRect(r[0], r[1], r[2], r[3]) : new DOMRect(); };

function cached(e, name, make) {
    let all = lists.get(e);
    if (!all) lists.set(e, all = { __proto__: null });
    return all[name] || (all[name] = make());
}
const scrollArgs = (x, y, was) => {
    if (typeof x === 'object' && x) return [x.left === undefined ? was[0] : +x.left, x.top === undefined ? was[1] : +x.top];
    return [+x || 0, +y || 0];
};
class Element extends Node {
    get nodeName() { return this.tagName; }
    get tagName() { const n = $.name(idOf(this)); return isHtml(this) ? upper(n) : n; }
    get localName() { return $.name(idOf(this)); }
    get prefix() { return null; }
    get namespaceURI() { return isHtml(this) ? 'http://www.w3.org/1999/xhtml' : 'http://www.w3.org/2000/svg'; }
    get id() { return $.attr(idOf(this), 'id') || ''; }
    set id(v) { setAttribute(this, 'id', str(v)); }
    get className() { return $.attr(idOf(this), 'class') || ''; }
    set className(v) { setAttribute(this, 'class', str(v)); }
    get classList() { return cached(this, 'classList', () => new DOMTokenList(this, 'class')); }
    set classList(v) { this.className = v; }
    get part() { return cached(this, 'part', () => new DOMTokenList(this, 'part')); }
    get slot() { return this.getAttribute('slot') || ''; }
    set slot(v) { this.setAttribute('slot', v); }
    get shadowRoot() { const r = $.shadow(idOf(this)); return r >= 0 && !$.isClosed(r) ? wrap(r) : null; }
    attachShadow(o) {
        const mode = o && o.mode;
        if (mode !== 'open' && mode !== 'closed') throw new TypeError("Failed to execute 'attachShadow' on 'Element': a mode is needed.");
        const id = $.attachShadow(idOf(this), mode === 'closed');
        if (id < 0) fail('NotSupportedError', $.shadow(idOf(this)) >= 0 ? 'Shadow root cannot be created on a host which already hosts a shadow tree.' : 'This element does not support attachShadow');
        shadows = true;
        const r = wrap(id);
        rootWith(r).delegates = !!o.delegatesFocus;
        if (o.slotAssignment === 'manual') $.byHand(id);
        slotsMoved();
        return r;
    }
    get attributes() {
        return cached(this, 'attributes', () => proxyOf(NamedNodeMap, () => {
            const list = attributeNames(this).map((n) => new Attr(this, n));
            list.element = this;
            return list;
        }));
    }
    getAttribute(n) { return $.attr(idOf(this), lower(n)); }
    getAttributeNS(ns, n) { return this.getAttribute(n); }
    getAttributeNode(n) { return this.hasAttribute(n) ? new Attr(this, lower(n)) : null; }
    setAttributeNode(a) { this.setAttribute(a.name, a.value); return null; }
    getAttributeNames() { return attributeNames(this); }
    hasAttribute(n) { return $.attr(idOf(this), lower(n)) !== null; }
    hasAttributeNS(ns, n) { return this.hasAttribute(n); }
    hasAttributes() { return $.attrs(idOf(this)).length > 0; }
    setAttribute(n, v) {
        n = str(n);
        if (n === '' || /[\s"'>\/=\0]/.test(n)) fail('InvalidCharacterError', `Failed to execute 'setAttribute' on 'Element': '${n}' is not a valid attribute name.`);
        setAttribute(this, lower(n), str(v));
    }
    setAttributeNS(ns, n, v) { this.setAttribute(n, v); }
    removeAttribute(n) { n = lower(n); if ($.attr(idOf(this), n) !== null) setAttribute(this, n, null); }
    removeAttributeNS(ns, n) { this.removeAttribute(n); }
    removeAttributeNode(a) { this.removeAttribute(a.name); return a; }
    toggleAttribute(n, force) {
        const has = this.hasAttribute(n);
        if (force === undefined ? has : !force) { this.removeAttribute(n); return false; }
        if (!has) this.setAttribute(n, '');
        return true;
    }
    get innerHTML() { return $.html(idOf(this)); }
    set innerHTML(v) { replaceAll(this instanceof HTMLTemplateElement ? this.content : this, $.parse(v === null ? '' : str(v), $.name(idOf(this)))); }
    getHTML() { return this.innerHTML; }
    setHTMLUnsafe(v) { replaceAll(this instanceof HTMLTemplateElement ? this.content : this, declared($.parse(str(v), $.name(idOf(this))))); }
    get outerHTML() { return $.outer(idOf(this)); }
    set outerHTML(v) { const p = this.parentNode; if (p) this.replaceWith(...wrapAll($.parse(str(v), p instanceof Element ? $.name(idOf(p)) : 'body'))); }
    insertAdjacentHTML(where, html) {
        where = lower(where);
        const inside = where === 'afterbegin' || where === 'beforeend';
        const around = inside ? this : this.parentElement;
        if (!around) fail('NoModificationAllowedError', 'The element has no parent.');
        this.#adjacent(where, gather(wrapAll($.parse(str(html), $.name(idOf(around))))));
    }
    insertAdjacentElement(where, e) { this.#adjacent(lower(where), e); return e; }
    insertAdjacentText(where, t) { this.#adjacent(lower(where), document.createTextNode(str(t))); }
    #adjacent(where, n) {
        if (where === 'beforebegin') insert(this.parentNode, n, this);
        else if (where === 'afterbegin') insert(this, n, this.firstChild);
        else if (where === 'beforeend') insert(this, n, null);
        else if (where === 'afterend') insert(this.parentNode, n, this.nextSibling);
        else fail('SyntaxError', `The value provided ('${where}') is not one of 'beforebegin', 'afterbegin', 'beforeend', or 'afterend'.`);
    }
    matches(s) { const r = $.matches(idOf(this), str(s)); if (r === null) fail('SyntaxError', `'${s}' is not a valid selector.`); return r; }
    webkitMatchesSelector(s) { return this.matches(s); }
    closest(s) { const r = $.closest(idOf(this), str(s)); if (r === null) fail('SyntaxError', `'${s}' is not a valid selector.`); return wrap(r); }
    getBoundingClientRect() { return rectOf(this); }
    getClientRects() { const r = $.rect(idOf(this)); return r ? [rectOf(this)] : []; }
    checkVisibility() { return $.rect(idOf(this)) !== null; }
    get clientLeft() { return $.box(idOf(this))[0]; }
    get clientTop() { return $.box(idOf(this))[1]; }
    get clientWidth() { return Math.round($.box(idOf(this))[2]); }
    get clientHeight() { return Math.round($.box(idOf(this))[3]); }
    get scrollWidth() { return Math.round($.box(idOf(this))[4]); }
    get scrollHeight() { return Math.round($.box(idOf(this))[5]); }
    get scrollLeft() { return $.box(idOf(this))[6]; }
    set scrollLeft(v) { $.scroll(idOf(this), +v || 0, this.scrollTop); }
    get scrollTop() { return $.box(idOf(this))[7]; }
    set scrollTop(v) { $.scroll(idOf(this), this.scrollLeft, +v || 0); }
    scrollTo(x, y) { const [a, b] = scrollArgs(x, y, [this.scrollLeft, this.scrollTop]); $.scroll(idOf(this), a, b); }
    scroll(x, y) { this.scrollTo(x, y); }
    scrollBy(x, y) { const [a, b] = scrollArgs(x, y, [0, 0]); $.scroll(idOf(this), this.scrollLeft + a, this.scrollTop + b); }
    scrollIntoView(o) { $.scrollIntoView(idOf(this), o === false ? 'end' : typeof o === 'object' && o && o.block || 'start'); }
    scrollIntoViewIfNeeded() { $.scrollIntoView(idOf(this), 'nearest'); }
    setPointerCapture() {}
    releasePointerCapture() {}
    hasPointerCapture() { return false; }
    requestPointerLock() {}
    animate(frames, options) {
        const a = new Animation(new KeyframeEffect(this, frames, options));
        if (typeof options === 'object' && options && options.id !== undefined) a.id = str(options.id);
        a.play();
        return a;
    }
    getAnimations(o) { return goingOn(this, !!(o && o.subtree)); }
    requestFullscreen() { return Promise.reject(new TypeError('Fullscreen request denied')); }
}
hide(Element.prototype, parentNode);
hide(Element.prototype, childNode);
hide(Element.prototype, slotFor);
hide(Text.prototype, slotFor);
hide(Element.prototype, siblings);
hide(Element.prototype, byTag);
onEvents(Element.prototype, 'fullscreenchange fullscreenerror');
for (const n of ['role', 'ariaLabel', 'ariaHidden', 'ariaExpanded', 'ariaChecked', 'ariaSelected', 'ariaDisabled', 'ariaCurrent', 'ariaLive', 'ariaPressed', 'ariaValueNow', 'ariaValueText']) {
    const attr = n === 'role' ? n : 'aria-' + lower(n.slice(4));
    defineProperty(Element.prototype, n, { get() { return this.getAttribute(attr); }, set(v) { if (v === null) this.removeAttribute(attr); else this.setAttribute(attr, v); }, enumerable: true, configurable: true });
}

/// Properties that are attributes: text, addresses, numbers, or whether they are there.
function reflect(C, kind, names) {
    for (const pair of names.split(' ')) {
        const [name, attr = lower(name)] = pair.split(':');
        const get = {
            text() { return $.attr(idOf(this), attr) || ''; },
            url() { const v = $.attr(idOf(this), attr); return v === null ? '' : resolve(v); },
            flag() { return $.attr(idOf(this), attr) !== null; },
            number() { return parseInt($.attr(idOf(this), attr)) || 0; },
        }[kind];
        const put = kind === 'flag' ? function (v) { if (v) setAttribute(this, attr, ''); else this.removeAttribute(attr); } : kind === 'number' ? function (v) { setAttribute(this, attr, str(v | 0)); } : function (v) { setAttribute(this, attr, str(v)); };
        defineProperty(C.prototype, name, { get, set: put, enumerable: true, configurable: true });
    }
}
const resolve = (address) => { const u = $.url(address, $.base()); return u ? u[0] : address; };

// Styles

const kebab = (n) => n.startsWith('--') ? n : n === 'cssFloat' ? 'float' : n.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase()).replace(/^(webkit|moz|ms)-/, '-$1-');
function declarations(text) {
    const out = new Map();
    let from = 0, depth = 0, quote = '';
    const add = (part) => {
        const colon = part.indexOf(':');
        if (colon < 0) return;
        let name = part.slice(0, colon).trim(), value = part.slice(colon + 1).trim();
        if (!name.startsWith('--')) name = name.toLowerCase();
        const important = /!\s*important$/i.test(value);
        if (important) value = value.replace(/\s*!\s*important$/i, '');
        if (name && value) out.delete(name), out.set(name, [value, important]);
    };
    for (let i = 0; i < text.length; i++) {
        const c = text[i];
        if (quote) { if (c === '\\') i++; else if (c === quote) quote = ''; } else if (c === '"' || c === "'") quote = c;
        else if (c === '(') depth++; else if (c === ')') depth--;
        else if (c === ';' && depth <= 0) add(text.slice(from, i)), from = i + 1;
        else if (c === '/' && text[i + 1] === '*') { const end = text.indexOf('*/', i + 2); text = text.slice(0, i) + text.slice(end < 0 ? text.length : end + 2); i--; }
    }
    add(text.slice(from));
    return out;
}
const known = new Map();
const isKnown = (name) => { let k = known.get(name); if (k === undefined) known.set(name, k = $.supports(name, 'inherit')); return k; };
const others = /^-?(webkit-|moz-|ms-)?(transition|animation|transform|filter|backdrop-filter|will-change|perspective|clip-path|user-select|touch-action|pointer-events|resize|outline|scroll|overscroll|contain|content-visibility|isolation|mix-blend-mode|column|break|page-break|hyphens|tab-size|writing-mode|direction|quotes|counter|object|zoom|caret-color|accent-color|color-scheme|text|font|tap-highlight|appearance|mask|box|line-clamp|inset|view-transition|container|offset|order|orphans|widows|unicode-bidi|speak|all|image-rendering|backface-visibility|shape|paint-order|gap)/;
const isProperty = (name) => isKnown(name) || others.test(name);
class CSSStyleDeclaration {
    #read; #write; #text = null; #map = new Map();
    constructor(read, write) { this.#read = read; this.#write = write; }
    static map(s) {
        const text = s.#read();
        if (text !== s.#text) s.#text = text, s.#map = declarations(text);
        return s.#map;
    }
    static save(s) {
        let out = '';
        for (const [k, [v, i]] of s.#map) out += (out ? ' ' : '') + `${k}: ${v}${i ? ' !important' : ''};`;
        s.#text = out;
        s.#write(out);
    }
    get cssText() { styleMap(this); return this.#text; }
    set cssText(v) { this.#write(str(v)); }
    get length() { return styleMap(this).size; }
    get parentRule() { return null; }
    item(i) { return [...styleMap(this).keys()][i] || ''; }
    getPropertyValue(n) { const v = styleMap(this).get(kebabName(n)); return v ? v[0] : shorthand(styleMap(this), kebabName(n)); }
    getPropertyPriority(n) { const v = styleMap(this).get(kebabName(n)); return v && v[1] ? 'important' : ''; }
    setProperty(n, v, priority) {
        n = kebabName(n);
        v = v == null ? '' : str(v).trim();
        if (v === '') return void this.removeProperty(n);
        if (!n.startsWith('--') && (!isProperty(n) || isKnown(n) && !$.supports(n, v))) return;
        const map = styleMap(this), old = map.get(n), important = lower(priority || '') === 'important';
        if (old && old[0] === v && old[1] === important) return;
        if (!n.startsWith('--')) for (const k of [...map.keys()]) if (k.startsWith(n + '-')) map.delete(k);
        if (old) { old[0] = v; old[1] = important; } else map.set(n, [v, important]);
        saveStyle(this);
    }
    removeProperty(n) {
        n = kebabName(n);
        const map = styleMap(this), old = map.get(n), before = map.size;
        for (const k of [...map.keys()]) if (k === n || !n.startsWith('--') && k.startsWith(n + '-')) map.delete(k);
        if (map.size !== before) saveStyle(this);
        return old ? old[0] : '';
    }
    [Symbol.iterator]() { return styleMap(this).keys(); }
}
const styleMap = CSSStyleDeclaration.map, saveStyle = CSSStyleDeclaration.save;
delete CSSStyleDeclaration.map;
delete CSSStyleDeclaration.save;
const kebabName = (n) => { n = str(n); return n.startsWith('--') ? n : n.toLowerCase(); };
const sides = ['top', 'right', 'bottom', 'left'];
function shorthand(map, name) {
    if (name === 'margin' || name === 'padding') {
        const v = sides.map((s) => map.get(name + '-' + s));
        if (v.every((x) => x)) return v.every((x) => x[0] === v[0][0]) ? v[0][0] : v.map((x) => x[0]).join(' ');
    }
    const m = /^(margin|padding)-(top|right|bottom|left)$/.exec(name), whole = m && map.get(m[1]);
    if (!whole) return '';
    const p = whole[0].split(/\s+/);
    return [p[0], p[1] ?? p[0], p[2] ?? p[0], p[3] ?? p[1] ?? p[0]][sides.indexOf(m[2])];
}
function styleProxy(style) {
    const p = new Proxy(style, {
        __proto__: null,
        get(t, k) {
            if (typeof k === 'symbol' || k in t) { const v = Reflect.get(t, k, t); return typeof v === 'function' && k !== 'constructor' ? bound(t, k, v) : v; }
            if (k >>> 0 == k) return t.item(k >>> 0);
            const n = kebab(k);
            const v = t.getPropertyValue(n);
            return v || isProperty(n) ? v : undefined;
        },
        set(t, k, v) {
            if (typeof k === 'symbol' || k in t) return Reflect.set(t, k, v, t);
            t.setProperty(kebab(k), v);
            return true;
        },
        has(t, k) { return k in t || typeof k === 'string' && isProperty(kebab(k)); },
    });
    return p;
}
const methods = new WeakMap();
function bound(t, k, f) {
    let all = methods.get(t);
    if (!all) methods.set(t, all = new Map());
    if (!all.has(k)) all.set(k, f.bind(t));
    return all.get(k);
}
const elementStyle = {
    get style() {
        return cached(this, 'style', () => styleProxy(new CSSStyleDeclaration(() => $.attr(idOf(this), 'style') || '', (v) => v ? setAttribute(this, 'style', v) : this.removeAttribute('style'))));
    },
    set style(v) { setAttribute(this, 'style', str(v)); },
};
const camel = (n) => n.replace(/-([a-z])/g, (_, c) => c.toUpperCase());
const dataset = {
    get dataset() {
        return cached(this, 'dataset', () => {
            const e = this, attr = (k) => 'data-' + k.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase());
            return new Proxy(new DOMStringMap(), {
                __proto__: null,
                get: (t, k) => typeof k === 'string' ? $.attr(idOf(e), attr(k)) ?? t[k] : t[k],
                set(t, k, v) { setAttribute(e, attr(str(k)), str(v)); return true; },
                has: (t, k) => typeof k === 'string' && $.attr(idOf(e), attr(k)) !== null || k in t,
                deleteProperty(t, k) { e.removeAttribute(attr(str(k))); return true; },
                ownKeys: () => attributeNames(e).filter((n) => n.startsWith('data-')).map((n) => camel(n.slice(5))),
                getOwnPropertyDescriptor(t, k) { const v = typeof k === 'string' ? $.attr(idOf(e), attr(k)) : null; return v === null ? undefined : { value: v, writable: true, enumerable: true, configurable: true }; },
            });
        });
    },
};
class DOMStringMap {}

class HTMLElement extends Element {
    constructor() {
        if (making < 0) {
            const name = names.get(new.target);
            if (name === undefined) throw new TypeError('Illegal constructor');
            if (upgrading) { const e = upgrading; upgrading = null; return e; }
            making = $.create(name);
        }
        super();
        if (names.has(new.target)) upgraded.set(this, new.target.observedAttributes ? [...new.target.observedAttributes].map(str) : []);
    }
    get innerText() { return $.innerText(idOf(this)); }
    set innerText(v) {
        const f = document.createDocumentFragment();
        str(v).split(/\r?\n/).forEach((line, i) => { if (i) f.appendChild(document.createElement('br')); if (line) f.appendChild(document.createTextNode(line)); });
        replaceAll(this, []);
        insert(this, f, null);
    }
    get outerText() { return this.innerText; }
    get hidden() { return this.hasAttribute('hidden'); }
    set hidden(v) { this.toggleAttribute('hidden', !!v); }
    get tabIndex() { const t = parseInt(this.getAttribute('tabindex')); return t === t ? t : $.focusable(idOf(this)) ? 0 : -1; }
    set tabIndex(v) { this.setAttribute('tabindex', v | 0); }
    get draggable() { return this.getAttribute('draggable') === 'true'; }
    set draggable(v) { this.setAttribute('draggable', !!v); }
    get contentEditable() { return this.getAttribute('contenteditable') ?? 'inherit'; }
    set contentEditable(v) { this.setAttribute('contenteditable', v); }
    get isContentEditable() { return false; }
    get spellcheck() { return this.getAttribute('spellcheck') !== 'false'; }
    set spellcheck(v) { this.setAttribute('spellcheck', !!v); }
    get offsetWidth() { return Math.round(rectOf(this).width); }
    get offsetHeight() { return Math.round(rectOf(this).height); }
    get offsetParent() {
        if (!$.rect(idOf(this)) || this === document.body || computed(this, 'position') === 'fixed') return null;
        for (let p = this.parentElement; p; p = p.parentElement) if (p === document.body || computed(p, 'position') !== 'static' || /^(td|th|table)$/.test(p.localName) && computed(this, 'position') === 'static') return p;
        return null;
    }
    #offset(side, scroll) {
        const p = this.offsetParent, own = rectOf(this)[side];
        if (!p || p === document.body && computed(p, 'position') === 'static') return Math.round(own + scroll);
        return Math.round(own - rectOf(p)[side] - (side === 'top' ? p.clientTop : p.clientLeft));
    }
    get offsetTop() { return this.#offset('top', G.scrollY); }
    get offsetLeft() { return this.#offset('left', G.scrollX); }
    focus(o) {
        let id = idOf(this);
        const root = shadows ? $.shadow(id) : -1;
        if (root >= 0 && rootWith(wrap(root)).delegates) {
            if ($.focus() >= 0 && $.holds(root, $.focus())) return;
            id = $.byTag(root, '*').find((e) => $.focusable(e) || $.shadow(e) >= 0) ?? -1;
            if (id >= 0 && !$.focusable(id)) return wrap(id).focus(o);
        }
        if (id >= 0 && $.focusable(id)) $.setFocus(id), refocus();
    }
    blur() { if ($.focus() === idOf(this)) $.setFocus(-1), refocus(); }
    click() { if (!$.disabled(idOf(this))) press(this, new PointerEvent('click', { bubbles: true, cancelable: true, composed: true })); }
    attachInternals() {
        if (!this.localName.includes('-')) fail('NotSupportedError', 'Unable to attach ElementInternals to non-custom elements.');
        if (internals.has(this)) fail('NotSupportedError', 'ElementInternals for the specified element was already attached.');
        const i = new ElementInternals(this);
        internals.set(this, i);
        return i;
    }
    get popover() { const v = this.getAttribute('popover'); return v === null ? null : /^(auto|)$/i.test(v) ? 'auto' : lower(v) === 'hint' ? 'hint' : 'manual'; }
    set popover(v) { if (v == null) this.removeAttribute('popover'); else this.setAttribute('popover', v); }
    showPopover() { if (canPop(this, false)) pop(this, true); }
    hidePopover() { if (canPop(this, true)) pop(this, false); }
    togglePopover(o) {
        const open = $.popped(idOf(this)), want = Object(o) === o ? o.force : o;
        if (open ? want !== true : want !== false) open ? this.hidePopover() : this.showPopover();
        return $.popped(idOf(this));
    }
}
// Popovers. The ones that close by themselves are listed from the first to the last opened.
const pops = [];
function canPop(e, open) {
    if (e.popover === null) fail('NotSupportedError', 'Not supported on elements that do not have a valid value for the \'popover\' attribute.');
    if (!open && !e.isConnected) fail('InvalidStateError', 'Invalid on disconnected popover elements.');
    return $.popped(idOf(e)) === open;
}
function pop(e, open) {
    const states = { oldState: open ? 'closed' : 'open', newState: open ? 'open' : 'closed' };
    if (!fire(e, 'beforetoggle', { cancelable: open, ...states }, ToggleEvent) && open) return;
    // Its listeners may have done it already.
    if ($.popped(idOf(e)) === open) return;
    if (open && e.popover !== 'manual') unpop(e), pops.push(e);
    else if (!open && pops.includes(e)) pops.splice(pops.indexOf(e), 1);
    $.pop(idOf(e), open);
    later(() => fire(e, 'toggle', states, ToggleEvent));
}
/// Closes those that don't have `inside` in them or in what opened them.
function unpop(inside) {
    for (const p of pops.slice().reverse()) if (!inside || !p.contains(inside)) pop(p, false);
}
hide(HTMLElement.prototype, elementStyle);
hide(HTMLElement.prototype, dataset);
reflect(HTMLElement, 'text', 'title lang dir accessKey nonce inputMode enterKeyHint');
reflect(HTMLElement, 'flag', 'inert autofocus');
onEvents(HTMLElement.prototype, everywhere);
class HTMLUnknownElement extends HTMLElement {}
class SVGAnimatedString {
    #element; #name;
    constructor(element, name) { this.#element = element; this.#name = name; }
    get baseVal() { return this.#element.getAttribute(this.#name) || ''; }
    set baseVal(v) { this.#element.setAttribute(this.#name, v); }
    get animVal() { return this.baseVal; }
    toString() { return this.baseVal; }
}
class SVGElement extends Element {
    get ownerSVGElement() { const p = this.parentElement; return p && p.closest('svg'); }
    get viewportElement() { return this.ownerSVGElement; }
    get className() { return new SVGAnimatedString(this, 'class'); }
    get href() { return /^(a|use|image|script|linearGradient|radialGradient|pattern|textPath)$/i.test(this.localName) ? new SVGAnimatedString(this, this.hasAttribute('href') ? 'href' : 'xlink:href') : undefined; }
    set className(v) { this.setAttribute('class', v); }
    focus() { HTMLElement.prototype.focus.call(this); }
    blur() { HTMLElement.prototype.blur.call(this); }
    getBBox() { const r = rectOf(this); return new DOMRect(0, 0, r.width, r.height); }
    getComputedTextLength() { return rectOf(this).width; }
    getTotalLength() { return 0; }
}
hide(SVGElement.prototype, elementStyle);
hide(SVGElement.prototype, dataset);
onEvents(SVGElement.prototype, everywhere);
reflect(SVGElement, 'number', 'tabIndex');
class SVGGraphicsElement extends SVGElement {}
class SVGSVGElement extends SVGGraphicsElement {}
class SVGAElement extends SVGGraphicsElement {}

// The kinds of HTML elements

const byElement = { __proto__: null };
function kind(C, tags) { for (const t of tags.split(' ')) byElement[t] = C; expose({ [C.name]: C }); }
function classOf(id) {
    const name = $.name(id);
    if ($.isForeign(id)) return name === 'svg' ? SVGSVGElement : name === 'a' ? SVGAElement : SVGElement;
    return byElement[name] || (name.includes('-') || plain.has(name) ? HTMLElement : HTMLUnknownElement);
}
const plain = new Set('abbr acronym address article aside b basefont bdi bdo big center cite code dd dfn dt em figcaption figure footer header hgroup i kbd main mark nav nobr noembed noframes noscript plaintext rb rp rt rtc ruby s samp search section small strike strong sub summary sup tt u var wbr'.split(' '));
for (const [name, tags] of keys({}).concat([
    ['HTMLHtmlElement', 'html'], ['HTMLHeadElement', 'head'], ['HTMLBodyElement', 'body'], ['HTMLDivElement', 'div'], ['HTMLSpanElement', 'span'], ['HTMLParagraphElement', 'p'], ['HTMLHeadingElement', 'h1 h2 h3 h4 h5 h6'],
    ['HTMLUListElement', 'ul'], ['HTMLOListElement', 'ol'], ['HTMLDListElement', 'dl'], ['HTMLPreElement', 'pre listing xmp'], ['HTMLQuoteElement', 'blockquote q'], ['HTMLBRElement', 'br'], ['HTMLHRElement', 'hr'], ['HTMLTableCaptionElement', 'caption'],
    ['HTMLTableColElement', 'col colgroup'], ['HTMLFieldSetElement', 'fieldset'], ['HTMLLegendElement', 'legend'], ['HTMLOptGroupElement', 'optgroup'], ['HTMLPictureElement', 'picture'], ['HTMLSourceElement', 'source'],
    ['HTMLMapElement', 'map'], ['HTMLObjectElement', 'object'], ['HTMLEmbedElement', 'embed'], ['HTMLParamElement', 'param'], ['HTMLModElement', 'del ins'], ['HTMLMenuElement', 'menu'], ['HTMLFontElement', 'font'], ['HTMLDataListElement', 'datalist'],
])) kind({ [name]: class extends HTMLElement {} }[name], tags);
const define = (C, text, url, flag, number) => { if (text) reflect(C, 'text', text); if (url) reflect(C, 'url', url); if (flag) reflect(C, 'flag', flag); if (number) reflect(C, 'number', number); };
define(byElement.source, 'type srcset sizes media', 'src');
define(byElement.fieldset, 'name', '', 'disabled');
define(byElement.optgroup, 'label', '', 'disabled');
define(byElement.ol, 'type', '', 'reversed', 'start');
define(byElement.map, 'name');

class HTMLBaseElement extends HTMLElement {}
define(HTMLBaseElement, 'target', 'href');
kind(HTMLBaseElement, 'base');
class HTMLMetaElement extends HTMLElement {}
define(HTMLMetaElement, 'name content httpEquiv:http-equiv charset media');
kind(HTMLMetaElement, 'meta');
class HTMLTitleElement extends HTMLElement { get text() { return this.textContent; } set text(v) { this.textContent = v; } }
kind(HTMLTitleElement, 'title');
class HTMLLIElement extends HTMLElement {}
define(HTMLLIElement, 'type', '', '', 'value');
kind(HTMLLIElement, 'li');
class HTMLTimeElement extends HTMLElement {}
define(HTMLTimeElement, 'dateTime');
kind(HTMLTimeElement, 'time');
class HTMLDataElement extends HTMLElement {}
define(HTMLDataElement, 'value');
kind(HTMLDataElement, 'data');

const urlParts = { protocol: 1, username: 2, password: 3, host: 4, hostname: 5, port: 6, pathname: 7, search: 8, hash: 9 };
/// The parts of an address as properties of something that has one.
function addressParts(proto, get, put) {
    for (const k of keys(urlParts)) defineProperty(proto, k, {
        get() { const u = $.url(get(this), $.base()); return u ? u[urlParts[k]] : k === 'protocol' ? ':' : ''; },
        set(v) { const u = $.setUrl(get(this), k, str(v)); if (u !== null) put(this, u); },
        enumerable: true, configurable: true,
    });
    defineProperty(proto, 'origin', { get() { const u = $.url(get(this), $.base()); return u ? u[10] : ''; }, enumerable: true, configurable: true });
}
class HTMLAnchorElement extends HTMLElement {
    get text() { return this.textContent; }
    set text(v) { this.textContent = v; }
    toString() { return this.href; }
}
define(HTMLAnchorElement, 'target rel download hreflang type ping referrerPolicy name', 'href');
hide(HTMLAnchorElement.prototype, { get relList() { return cached(this, 'relList', () => new DOMTokenList(this, 'rel')); } });
addressParts(HTMLAnchorElement.prototype, (e) => e.href, (e, u) => { e.href = u; });
kind(HTMLAnchorElement, 'a');
class HTMLAreaElement extends HTMLElement {}
define(HTMLAreaElement, 'target rel alt coords shape', 'href');
addressParts(HTMLAreaElement.prototype, (e) => e.href, (e, u) => { e.href = u; });
kind(HTMLAreaElement, 'area');

class HTMLImageElement extends HTMLElement {
    get src() { const v = this.getAttribute('src'); return v === null ? '' : resolve(v); }
    set src(v) { this.setAttribute('src', v); $.loadImage(idOf(this)); }
    get srcset() { return this.getAttribute('srcset') || ''; }
    set srcset(v) { this.setAttribute('srcset', v); $.loadImage(idOf(this)); }
    get currentSrc() { return $.image(idOf(this))[3]; }
    get complete() { return $.image(idOf(this))[0]; }
    get naturalWidth() { return $.image(idOf(this))[1]; }
    get naturalHeight() { return $.image(idOf(this))[2]; }
    get width() { return Math.round(rectOf(this).width) || parseInt(this.getAttribute('width')) || this.naturalWidth; }
    set width(v) { this.setAttribute('width', v); }
    get height() { return Math.round(rectOf(this).height) || parseInt(this.getAttribute('height')) || this.naturalHeight; }
    set height(v) { this.setAttribute('height', v); }
    get loading() { return this.getAttribute('loading') || 'eager'; }
    set loading(v) { this.setAttribute('loading', v); }
    decode() {
        return new Promise((done, no) => {
            if (this.complete) return done();
            this.addEventListener('load', () => done(), { once: true });
            this.addEventListener('error', () => no(new DOMException('The source image cannot be decoded.', 'EncodingError')), { once: true });
        });
    }
}
define(HTMLImageElement, 'alt sizes useMap crossOrigin decoding fetchPriority referrerPolicy name', '', 'isMap');
kind(HTMLImageElement, 'img image');
function Image(width, height) {
    const e = document.createElement('img');
    if (width !== undefined) e.setAttribute('width', width);
    if (height !== undefined) e.setAttribute('height', height);
    return e;
}
Image.prototype = HTMLImageElement.prototype;

class HTMLScriptElement extends HTMLElement {
    get text() { return this.textContent; }
    set text(v) { this.textContent = v; }
    get async() { return this.hasAttribute('async') || !$.isOrdered(idOf(this)); }
    set async(v) { $.setOrdered(idOf(this)); this.toggleAttribute('async', !!v); }
    static supports(t) { return t === 'classic' || t === 'module'; }
}
define(HTMLScriptElement, 'type charset crossOrigin integrity referrerPolicy fetchPriority', 'src', 'defer noModule');
kind(HTMLScriptElement, 'script');
const sheets = new WeakMap();
const sheetOf = (e) => {
    if (!e.isConnected) return null;
    let s = sheets.get(e);
    if (!s) sheets.set(e, s = new CSSStyleSheet(e));
    return s;
};
class HTMLStyleElement extends HTMLElement { get sheet() { return sheetOf(this); } get disabled() { return false; } set disabled(v) {} }
define(HTMLStyleElement, 'media type');
kind(HTMLStyleElement, 'style');
class HTMLLinkElement extends HTMLElement {
    get sheet() { return /\bstylesheet\b/i.test(this.rel) && $.sheetReady(idOf(this)) ? sheetOf(this) : null; }
    get relList() { return cached(this, 'relList', () => new DOMTokenList(this, 'rel')); }
}
define(HTMLLinkElement, 'rel media type hreflang as crossOrigin sizes integrity referrerPolicy', 'href', 'disabled');
kind(HTMLLinkElement, 'link');
class HTMLTemplateElement extends HTMLElement { get content() { return wrap($.template(idOf(this))); } }
kind(HTMLTemplateElement, 'template');
class HTMLSlotElement extends HTMLElement {
    assignedNodes(o) {
        const own = wrapAll($.given(idOf(this)));
        if (!o || !o.flatten || $.host($.root(idOf(this))) < 0) return own;
        return (own.length ? own : [...this.childNodes].filter((n) => n.nodeType === 1 || n.nodeType === 3)).flatMap((n) => n instanceof HTMLSlotElement && $.host($.root(idOf(n))) >= 0 ? n.assignedNodes(o) : [n]);
    }
    assignedElements(o) { return this.assignedNodes(o).filter((n) => n.nodeType === 1); }
    assign(...nodes) { $.assign(idOf(this), nodes.map(idOf).join()); slotsMoved(); }
}
define(HTMLSlotElement, 'name');
kind(HTMLSlotElement, 'slot');
class HTMLIFrameElement extends HTMLElement {
    get contentWindow() { const w = $.frameWindow(idOf(this)); return w && windowOf(w[0]); }
    /// Documents of others live in machines of their own. Only one that is still empty can be
    /// written into from here.
    get contentDocument() { const w = $.frameWindow(idOf(this)); return w && w[1] && (w[2] || drafts.has(this)) ? draft(this) : null; }
    getSVGDocument() { return null; }
}
const drafts = new WeakMap();
function draft(e) {
    let d = drafts.get(e);
    if (d) return d;
    d = document.implementation.createHTMLDocument('');
    drafts.set(e, d);
    let words = null, waiting = false, writing = false;
    const put = () => { waiting = false; $.fillFrame(idOf(e), words !== null ? words : '<!DOCTYPE html>' + d.documentElement.outerHTML); };
    const soon = () => { if (!waiting) waiting = true, later(put); };
    const write = (...all) => {
        if (words === null) words = '';
        words += all.map(str).join('');
        writing = true;
        const parsed = new DOMParser().parseFromString(words, 'text/html');
        d.head.innerHTML = parsed.head.innerHTML;
        d.body.innerHTML = parsed.body.innerHTML;
        soon();
    };
    const own = { open() { words = ''; return d; }, write, writeln(...all) { write(...all, '\n'); }, close() { if (words !== null) soon(); } };
    for (const k of keys(own)) defineProperty(d, k, { value: own[k], configurable: true, writable: true });
    defineProperty(d, 'defaultView', { get: () => e.contentWindow, configurable: true });
    new MutationObserver(() => { if (writing) writing = false; else words = null, soon(); }).observe(d, { subtree: true, childList: true, attributes: true, characterData: true });
    return d;
}
define(HTMLIFrameElement, 'name width height allow loading referrerPolicy srcdoc sandbox', 'src', 'allowFullscreen');
kind(HTMLIFrameElement, 'iframe frame');
// Matrices have 16 numbers, column by column, as in CSS.
const still = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
const places = [['a', 0], ['b', 1], ['c', 4], ['d', 5], ['e', 12], ['f', 13]];
const product = (a, b) => { const out = []; for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) out.push(a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3]); return out; };
const six = (a, b, c, d, e, f) => [a, b, 0, 0, c, d, 0, 0, 0, 0, 1, 0, e, f, 0, 1];
const turnOf = (degrees) => { const r = degrees * Math.PI / 180; return [Math.cos(r), Math.sin(r)]; };
let cellsOf;
class DOMMatrixReadOnly {
    #m = still.slice();
    static { cellsOf = (m) => m.#m; }
    constructor(from) {
        if (typeof from === 'string') {
            const all = from.trim();
            if (all && all !== 'none') {
                const [, name, list] = /^(matrix|matrix3d)\(([^)]*)\)$/.exec(all) || [];
                if (name) this.#m = numbersOf(list.split(','));
                else { const m = $.transformOf && $.transformOf(all); if (!m) throw new DOMException(`Failed to parse '${all}'.`, 'SyntaxError'); this.#m = numbersOf(m); }
            }
        } else if (from !== undefined && from !== null) this.#m = numbersOf([...from]);
    }
    static fromMatrix(m = {}) {
        const out = new this(), t = cellsOf(out);
        for (const [n, i] of places) if (m[n] !== undefined) t[i] = +m[n];
        for (let i = 0; i < 16; i++) { const v = m[`m${(i >> 2) + 1}${i % 4 + 1}`]; if (v !== undefined) t[i] = +v; }
        return out;
    }
    static fromFloat32Array(a) { return new this(a); }
    static fromFloat64Array(a) { return new this(a); }
    get is2D() { const m = this.#m; return [2, 3, 6, 7, 8, 9, 11, 14].every((i) => !m[i]) && m[10] === 1 && m[15] === 1; }
    get isIdentity() { return this.#m.every((v, i) => v === still[i]); }
    #new(m) { const out = new DOMMatrix(); cellsOf(out).splice(0, 16, ...m); return out; }
    multiply(o) { return this.#new(product(this.#m, cellsOf(DOMMatrix.fromMatrix(o)))); }
    translate(x = 0, y = 0, z = 0) { return this.#new(product(this.#m, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, +x, +y, +z, 1])); }
    scale(x = 1, y = x, z = 1, ox = 0, oy = 0, oz = 0) { return this.#new(product(product(product(this.#m, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, ox, oy, oz, 1]), [+x, 0, 0, 0, 0, +y, 0, 0, 0, 0, +z, 0, 0, 0, 0, 1]), [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -ox, -oy, -oz, 1])); }
    scale3d(s = 1, x, y, z) { return this.scale(s, s, s, x, y, z); }
    rotate(x = 0, y, z) {
        if (y === undefined && z === undefined) { z = x; x = 0; }
        let m = this.#m;
        const [cz, sz] = turnOf(+z || 0), [cy, sy] = turnOf(+y || 0), [cx, sx] = turnOf(+x || 0);
        m = product(m, six(cz, sz, -sz, cz, 0, 0));
        m = product(m, [cy, 0, -sy, 0, 0, 1, 0, 0, sy, 0, cy, 0, 0, 0, 0, 1]);
        return this.#new(product(m, [1, 0, 0, 0, 0, cx, sx, 0, 0, -sx, cx, 0, 0, 0, 0, 1]));
    }
    rotateFromVector(x = 0, y = 0) { return this.rotate(Math.atan2(y, x) * 180 / Math.PI); }
    rotateAxisAngle(x = 0, y = 0, z = 0, angle = 0) {
        const l = Math.hypot(x, y, z);
        if (!l) return this.#new(this.#m);
        x /= l; y /= l; z /= l;
        const [c, s] = turnOf(angle), t = 1 - c;
        return this.#new(product(this.#m, [t * x * x + c, t * x * y + s * z, t * x * z - s * y, 0, t * x * y - s * z, t * y * y + c, t * y * z + s * x, 0, t * x * z + s * y, t * y * z - s * x, t * z * z + c, 0, 0, 0, 0, 1]));
    }
    skewX(a = 0) { const [c, s] = turnOf(a); return this.#new(product(this.#m, six(1, 0, s / c, 1, 0, 0))); }
    skewY(a = 0) { const [c, s] = turnOf(a); return this.#new(product(this.#m, six(1, s / c, 0, 1, 0, 0))); }
    flipX() { return this.#new(product(this.#m, six(-1, 0, 0, 1, 0, 0))); }
    flipY() { return this.#new(product(this.#m, six(1, 0, 0, -1, 0, 0))); }
    inverse() {
        // Rows are taken off each other until the left half is the matrix that does nothing.
        const rows = [0, 1, 2, 3].map((r) => [0, 1, 2, 3].map((c) => this.#m[c * 4 + r]).concat([0, 1, 2, 3].map((c) => +(c === r))));
        for (let i = 0; i < 4; i++) {
            let best = i;
            for (let r = i + 1; r < 4; r++) if (Math.abs(rows[r][i]) > Math.abs(rows[best][i])) best = r;
            if (!rows[best][i] || rows[best][i] !== rows[best][i]) return this.#new(Array(16).fill(NaN));
            [rows[i], rows[best]] = [rows[best], rows[i]];
            const by = rows[i][i];
            rows[i] = rows[i].map((v) => v / by);
            for (let r = 0; r < 4; r++) if (r !== i && rows[r][i]) { const k = rows[r][i]; rows[r] = rows[r].map((v, c) => v - k * rows[i][c]); }
        }
        return this.#new([0, 1, 2, 3].flatMap((c) => rows.map((r) => r[4 + c] + 0)));
    }
    transformPoint(p = {}) {
        const m = this.#m, v = [+p.x || 0, +p.y || 0, +p.z || 0, p.w === undefined ? 1 : +p.w];
        return new DOMPoint(...[0, 1, 2, 3].map((r) => m[r] * v[0] + m[4 + r] * v[1] + m[8 + r] * v[2] + m[12 + r] * v[3]));
    }
    toFloat32Array() { return new Float32Array(this.#m); }
    toFloat64Array() { return new Float64Array(this.#m); }
    toString() { return this.is2D ? `matrix(${places.map(([, i]) => this.#m[i]).join(', ')})` : `matrix3d(${this.#m.join(', ')})`; }
    toJSON() { const out = { is2D: this.is2D, isIdentity: this.isIdentity }; for (const [n, i] of places) out[n] = this.#m[i]; for (let i = 0; i < 16; i++) out[`m${(i >> 2) + 1}${i % 4 + 1}`] = this.#m[i]; return out; }
}
const numbersOf = (all) => {
    all = all.map(Number);
    if (all.length === 6) return six(...all);
    if (all.length !== 16) throw new TypeError("Failed to construct 'DOMMatrix': The sequence must contain 6 elements for a 2D matrix or 16 elements for a 3D matrix.");
    return all;
};
class DOMMatrix extends DOMMatrixReadOnly {
    #set(m) { cellsOf(this).splice(0, 16, ...cellsOf(m)); return this; }
    multiplySelf(o) { return this.#set(this.multiply(o)); }
    preMultiplySelf(o) { return this.#set(DOMMatrix.fromMatrix(o).multiply(this)); }
    translateSelf(...a) { return this.#set(this.translate(...a)); }
    scaleSelf(...a) { return this.#set(this.scale(...a)); }
    scale3dSelf(...a) { return this.#set(this.scale3d(...a)); }
    rotateSelf(...a) { return this.#set(this.rotate(...a)); }
    rotateFromVectorSelf(...a) { return this.#set(this.rotateFromVector(...a)); }
    rotateAxisAngleSelf(...a) { return this.#set(this.rotateAxisAngle(...a)); }
    skewXSelf(a) { return this.#set(this.skewX(a)); }
    skewYSelf(a) { return this.#set(this.skewY(a)); }
    invertSelf() { return this.#set(this.inverse()); }
    setMatrixValue(v) { return this.#set(new DOMMatrix(str(v))); }
}
for (const [n, i] of places.concat(still.map((_, i) => [`m${(i >> 2) + 1}${i % 4 + 1}`, i]))) {
    const get = function () { return cellsOf(this)[i]; };
    defineProperty(DOMMatrixReadOnly.prototype, n, { get, enumerable: true, configurable: true });
    defineProperty(DOMMatrix.prototype, n, { get, set(v) { cellsOf(this)[i] = +v; }, enumerable: true, configurable: true });
}
class DOMPointReadOnly {
    constructor(x = 0, y = 0, z = 0, w = 1) { this.x = +x; this.y = +y; this.z = +z; this.w = +w; }
    static fromPoint(p = {}) { return new this(p.x, p.y, p.z, p.w); }
    matrixTransform(m) { return DOMMatrix.fromMatrix(m).transformPoint(this); }
    toJSON() { const { x, y, z, w } = this; return { x, y, z, w }; }
}
class DOMPoint extends DOMPointReadOnly {}
expose({ DOMMatrixReadOnly, DOMMatrix, WebKitCSSMatrix: DOMMatrix, DOMPointReadOnly, DOMPoint });

// Drawing. Paths are lists of numbers: which step it is, and what it needs. `canvas.rs` reads them.

const finite = (list) => { for (let i = 0; i < list.length; i++) { const v = list[i] = +list[i]; if (v - v !== 0) return false; } return true; };
const clamped = (bytes) => new Uint8ClampedArray(bytes.buffer);
const sizeError = (what) => new DOMException(`The ${what} provided is 0.`, 'IndexSizeError');
let pathOf, forgetPath;
class CanvasPath {
    // An SVG path in here is text, and other paths are lists.
    #p = [];
    static { pathOf = (o) => o.#p; forgetPath = (o) => { o.#p = []; }; }
    moveTo(x, y) { if ((x = +x) - x === 0 && (y = +y) - y === 0) this.#p.push(1, x, y); }
    lineTo(x, y) { if ((x = +x) - x === 0 && (y = +y) - y === 0) this.#p.push(2, x, y); }
    bezierCurveTo(...a) { if (finite(a)) this.#p.push(3, a[0], a[1], a[2], a[3], a[4], a[5]); }
    quadraticCurveTo(...a) { if (finite(a)) this.#p.push(8, a[0], a[1], a[2], a[3]); }
    closePath() { this.#p.push(4); }
    arc(x, y, r, from, to, back = false) { this.ellipse(x, y, r, r, 0, from, to, back); }
    ellipse(x, y, rx, ry, turn, from, to, back = false) {
        const a = [x, y, rx, ry, turn, from, to];
        if (!finite(a)) return;
        if (a[2] < 0 || a[3] < 0) throw new DOMException(`The ${a[2] < 0 ? 'major-axis' : 'minor-axis'} radius provided (${a[2] < 0 ? a[2] : a[3]}) is negative.`, 'IndexSizeError');
        this.#p.push(5, a[0], a[1], a[2], a[3], a[4], a[5], a[6], back ? 1 : 0);
    }
    arcTo(...a) {
        if (!finite(a)) return;
        if (a[4] < 0) throw new DOMException(`The radius provided (${a[4]}) is negative.`, 'IndexSizeError');
        this.#p.push(6, a[0], a[1], a[2], a[3], a[4]);
    }
    rect(x, y, w, h) { const a = [x, y, w, h]; if (finite(a)) this.#p.push(1, a[0], a[1], 2, a[0] + a[2], a[1], 2, a[0] + a[2], a[1] + a[3], 2, a[0], a[1] + a[3], 4); }
    roundRect(x, y, w, h, radii = 0) {
        const a = [x, y, w, h];
        if (!finite(a)) return;
        const all = (isArray(radii) ? radii : typeof radii === 'object' && radii && radii[Symbol.iterator] ? [...radii] : [radii]).map((r) => typeof r === 'object' && r ? [+r.x || 0, +r.y || 0] : [+r, +r]);
        if (!all.length || all.length > 4) throw new RangeError(`${all.length} radii provided. Between one and four radii are necessary.`);
        for (const r of all) { if (!finite(r)) return; if (r[0] < 0 || r[1] < 0) throw new RangeError(`Radius value ${r[0] < 0 ? r[0] : r[1]} is negative.`); }
        const [p, q = p, r = p, s = q] = all;
        this.#p.push(7, ...a, ...p, ...q, ...r, ...s);
    }
}
class Path2D extends CanvasPath {
    constructor(from) {
        super();
        if (from instanceof Path2D) pathOf(this).push(...pathOf(from));
        else if (from !== undefined) pathOf(this).push(9, 1, 0, 0, 1, 0, 0, str(from));
    }
    addPath(path, m) { const t = cellsOf(DOMMatrix.fromMatrix(m)); pathOf(this).push(9, t[0], t[1], t[4], t[5], t[12], t[13], pathOf(path).slice()); }
}

const mixes = {}, caps = { butt: 0, round: 1, square: 2 }, joins = { miter: 0, round: 1, bevel: 2 };
'source-over source-in source-out source-atop destination-over destination-in destination-out destination-atop lighter copy xor multiply screen overlay darken lighten color-dodge color-burn hard-light soft-light difference exclusion hue saturation color luminosity'.split(' ').forEach((n, i) => { mixes[n] = i; });
const baselines = { alphabetic: 0, top: 1, hanging: 2, middle: 3, ideographic: 4, bottom: 5 };
const aligns = { start: 1, end: 1, left: 1, right: 1, center: 1 };
const owns = (o, k) => Object.hasOwn(o, k);
// Colors as a number and as they are given back. Pages use the same few again and again.
const colors = new Map();
const colorOf = (text) => {
    let c = colors.get(text);
    if (c === undefined) {
        if (colors.size > 5000) colors.clear();
        colors.set(text, c = $.canvasColor(text));
    }
    return c;
};
let inkOf, pictureOf;
class CanvasGradient {
    #ink; #stops = [];
    static { const old = inkOf; inkOf = (o) => #ink in o ? o.#ink.concat(...o.#stops) : null; }
    static make(ink) { const g = new CanvasGradient(); g.#ink = ink; return g; }
    addColorStop(at, color) {
        at = +at;
        if (at - at !== 0) throw new TypeError("Failed to execute 'addColorStop' on 'CanvasGradient': The provided double value is non-finite.");
        if (at < 0 || at > 1) throw new DOMException(`The provided value (${at}) is outside the range (0.0, 1.0).`, 'IndexSizeError');
        const c = colorOf(str(color));
        if (!c) throw new DOMException(`The value provided ('${color}') could not be parsed as a color.`, 'SyntaxError');
        let i = this.#stops.length;
        while (i > 0 && this.#stops[i - 1][0] > at) i--;
        this.#stops.splice(i, 0, [at, c[0]]);
    }
}
const makeGradient = CanvasGradient.make;
delete CanvasGradient.make;
let tilesOf, makePattern;
class CanvasPattern {
    #from; #across; #down; #by = [1, 0, 0, 1, 0, 0];
    static { tilesOf = (o) => [3, o.#from, o.#across, o.#down, ...o.#by]; makePattern = (from, across, down) => { const p = new CanvasPattern(); p.#from = from; p.#across = +across; p.#down = +down; return p; }; }
    setTransform(m) { const t = cellsOf(DOMMatrix.fromMatrix(m)); this.#by = [t[0], t[1], t[4], t[5], t[12], t[13]]; }
}
class TextMetrics {}
class ImageData {
    #w; #h; #d;
    constructor(a, b, c) {
        const given = typeof a === 'object' && a;
        const w = (given ? b : a) >>> 0;
        if (!w) throw sizeError('source width');
        if (given) {
            if (!(a instanceof Uint8ClampedArray)) throw new TypeError("Failed to construct 'ImageData': parameter 1 is not of type 'Uint8ClampedArray'.");
            if (!a.length || a.length % 4) throw new DOMException('The input data length is not a multiple of 4.', 'InvalidStateError');
            if (a.length / 4 % w) throw new DOMException('The input data length is not a multiple of (4 * width).', 'IndexSizeError');
            this.#h = a.length / 4 / w;
            if (c !== undefined && c >>> 0 !== this.#h) throw new DOMException('The input data length is not equal to (4 * width * height).', 'IndexSizeError');
            this.#d = a;
        } else {
            this.#h = b >>> 0;
            if (!this.#h) throw sizeError('source height');
            this.#d = new Uint8ClampedArray(w * this.#h * 4);
        }
        this.#w = w;
    }
    get width() { return this.#w; }
    get height() { return this.#h; }
    get data() { return this.#d; }
    get colorSpace() { return 'srgb'; }
}

const unattached = (w, h) => { const c = document.createElement('canvas'); c.width = w; c.height = h; return c; };
let innerOf;
class ImageBitmap {
    #c; #w; #h;
    static { innerOf = (b) => b.#c; }
    static make(c) { const b = new ImageBitmap(); b.#c = c; b.#w = c.width; b.#h = c.height; return b; }
    get width() { return this.#c ? this.#w : 0; }
    get height() { return this.#c ? this.#h : 0; }
    close() { if (this.#c) $.canvasReset(idOf(this.#c)); this.#c = null; }
}
const makeBitmap = ImageBitmap.make;
delete ImageBitmap.make;
class OffscreenCanvas extends EventTarget {
    #c;
    static { const old = innerOf; innerOf = (b) => #c in b ? b.#c : old(b); }
    constructor(w, h) { super(); this.#c = w instanceof HTMLCanvasElement ? w : unattached(w, h); }
    get width() { return this.#c.width; }
    set width(v) { this.#c.width = v; }
    get height() { return this.#c.height; }
    set height(v) { this.#c.height = v; }
    getContext(kind, o) { return contextOf(this.#c, kind, o, this); }
    convertToBlob(o) { return new Promise((done, no) => { try { this.#c.toBlob((b) => b ? done(b) : no(new DOMException('Encoding of the source image has failed.', 'EncodingError')), o && o.type, o && o.quality); } catch (e) { no(e); } }); }
    transferToImageBitmap() { const c = unattached(this.width, this.height); contextOf(c, '2d').drawImage(this, 0, 0); $.canvasReset(idOf(this.#c)); return makeBitmap(c); }
}
// What can be drawn, as [its node, width, height]. None if it is not there yet.
pictureOf = (o) => {
    if (o instanceof HTMLImageElement) {
        const [complete, w, h] = $.image(idOf(o));
        if (!complete) return null;
        if (!w && o.getAttribute('src')) throw new DOMException("The HTMLImageElement provided is in the 'broken' state.", 'InvalidStateError');
        return w && h ? [idOf(o), w, h] : null;
    }
    if (o instanceof HTMLVideoElement) return o.readyState >= 2 && o.videoWidth ? [idOf(o), o.videoWidth, o.videoHeight] : null;
    if (o instanceof ImageBitmap || o instanceof OffscreenCanvas) { o = innerOf(o); if (!o) throw new DOMException('The image source is detached.', 'InvalidStateError'); }
    if (o instanceof HTMLCanvasElement) {
        if (!o.width || !o.height) throw new DOMException('The image argument is a canvas element with a width or height of 0.', 'InvalidStateError');
        return [idOf(o), o.width, o.height];
    }
    throw new TypeError("The provided value is not of type '(CSSImageValue or HTMLCanvasElement or HTMLImageElement or HTMLVideoElement or ImageBitmap or OffscreenCanvas or SVGImageElement or VideoFrame)'.");
};

const begin = () => ({
    t: [1, 0, 0, 1, 0, 0], clip: 0, alpha: 1, mix: 'source-over', smooth: true, quality: 'low', fill: [255, '#000000'], stroke: [255, '#000000'],
    width: 1, cap: 'butt', join: 'miter', miter: 10, dash: [], dashAt: 0, shadow: [0, 'rgba(0, 0, 0, 0)'], blur: 0, sx: 0, sy: 0,
    font: '10px sans-serif', align: 'start', base: 'alphabetic', dir: 'inherit', spacing: 0, spacingText: '0px', filter: 'none', kerning: 'auto', rendering: 'auto', variant: 'normal', stretch: 'normal', words: '0px',
});
const contexts = new WeakMap();
let resetContext;
class CanvasRenderingContext2D extends CanvasPath {
    #c; #id; #s = begin(); #all = []; #opaque = false; #owner; #o;
    static { resetContext = (x) => { x.#s = begin(); x.#all = []; forgetPath(x); x.#paper(); }; }
    static make(c, o, owner) { const x = new CanvasRenderingContext2D(); x.#c = c; x.#owner = owner; x.#id = idOf(c); x.#o = o || {}; x.#opaque = x.#o.alpha === false; x.#paper(); return x; }
    #paper() { if (this.#opaque) $.canvasDraw(this.#id, [1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0], 0, 255, [1, 0, 0, 2, 1e5, 0, 2, 1e5, 1e5, 2, 0, 1e5, 4], 0); }
    #how() { const s = this.#s, t = s.t; return [t[0], t[1], t[2], t[3], t[4], t[5], s.alpha, mixes[s.mix], s.clip, s.smooth ? 1 : 0, s.shadow[0], s.blur, s.sx, s.sy]; }
    #ink(v) { return isArray(v) ? v[0] : v instanceof CanvasPattern ? tilesOf(v) : inkOf(v); }
    #pen() { const s = this.#s; return [s.width, caps[s.cap], joins[s.join], s.miter, s.dashAt, ...s.dash]; }
    #moved(t) { this.#s.t = t; pathOf(this).push(0, ...t); }
    #by(a, b, c, d, e, f) { const t = this.#s.t; this.#moved([t[0] * a + t[2] * b, t[1] * a + t[3] * b, t[0] * c + t[2] * d, t[1] * c + t[3] * d, t[0] * e + t[2] * f + t[4], t[1] * e + t[3] * f + t[5]]); }
    // Either the path that is being made, or one that is given, which is transformed only now.
    #path(p) { return p instanceof Path2D ? [0, ...this.#s.t, 9, 1, 0, 0, 1, 0, 0, pathOf(p)] : pathOf(this); }

    get canvas() { return this.#owner || this.#c; }
    getContextAttributes() { return { alpha: !this.#opaque, colorSpace: 'srgb', desynchronized: false, willReadFrequently: !!this.#o.willReadFrequently }; }
    isContextLost() { return false; }
    save() { const s = this.#s; this.#all.push({ ...s }); }
    restore() { const s = this.#all.pop(); if (s) { this.#s = s; pathOf(this).push(0, ...s.t); } }
    reset() { $.canvasReset(this.#id); resetContext(this); }

    get globalAlpha() { return this.#s.alpha; }
    set globalAlpha(v) { v = +v; if (v >= 0 && v <= 1) this.#s.alpha = v; }
    get globalCompositeOperation() { return this.#s.mix; }
    set globalCompositeOperation(v) { if (owns(mixes, v)) this.#s.mix = str(v); }
    get imageSmoothingEnabled() { return this.#s.smooth; }
    set imageSmoothingEnabled(v) { this.#s.smooth = !!v; }
    get imageSmoothingQuality() { return this.#s.quality; }
    set imageSmoothingQuality(v) { if (v === 'low' || v === 'medium' || v === 'high') this.#s.quality = v; }
    get filter() { return this.#s.filter; }
    set filter(v) { this.#s.filter = str(v); }
    #paint(v, old) { return v instanceof CanvasGradient || v instanceof CanvasPattern ? v : colorOf(str(v)) || old; }
    get fillStyle() { const v = this.#s.fill; return isArray(v) ? v[1] : v; }
    set fillStyle(v) { this.#s.fill = this.#paint(v, this.#s.fill); }
    get strokeStyle() { const v = this.#s.stroke; return isArray(v) ? v[1] : v; }
    set strokeStyle(v) { this.#s.stroke = this.#paint(v, this.#s.stroke); }
    get shadowColor() { return this.#s.shadow[1]; }
    set shadowColor(v) { this.#s.shadow = colorOf(str(v)) || this.#s.shadow; }
    get shadowBlur() { return this.#s.blur; }
    set shadowBlur(v) { v = +v; if (v >= 0 && v < Infinity) this.#s.blur = v; }
    get shadowOffsetX() { return this.#s.sx; }
    set shadowOffsetX(v) { v = +v; if (v - v === 0) this.#s.sx = v; }
    get shadowOffsetY() { return this.#s.sy; }
    set shadowOffsetY(v) { v = +v; if (v - v === 0) this.#s.sy = v; }

    get lineWidth() { return this.#s.width; }
    set lineWidth(v) { v = +v; if (v > 0 && v < Infinity) this.#s.width = v; }
    get lineCap() { return this.#s.cap; }
    set lineCap(v) { if (owns(caps, v)) this.#s.cap = str(v); }
    get lineJoin() { return this.#s.join; }
    set lineJoin(v) { if (owns(joins, v)) this.#s.join = str(v); }
    get miterLimit() { return this.#s.miter; }
    set miterLimit(v) { v = +v; if (v > 0 && v < Infinity) this.#s.miter = v; }
    get lineDashOffset() { return this.#s.dashAt; }
    set lineDashOffset(v) { v = +v; if (v - v === 0) this.#s.dashAt = v; }
    setLineDash(list) { const d = [...list]; if (finite(d) && d.every((v) => v >= 0)) this.#s.dash = d.length % 2 ? d.concat(d) : d; }
    getLineDash() { return this.#s.dash.slice(); }

    translate(x, y) { const a = [x, y]; if (finite(a)) this.#by(1, 0, 0, 1, a[0], a[1]); }
    scale(x, y) { const a = [x, y]; if (finite(a)) this.#by(a[0], 0, 0, a[1], 0, 0); }
    rotate(r) { r = +r; if (r - r === 0) { const c = Math.cos(r), s = Math.sin(r); this.#by(c, s, -s, c, 0, 0); } }
    transform(...a) { if (finite(a)) this.#by(a[0], a[1], a[2], a[3], a[4], a[5]); }
    setTransform(...a) {
        if (a.length < 6) { const m = cellsOf(DOMMatrix.fromMatrix(a[0])); a = places.map(([, i]) => m[i]); }
        if (finite(a)) this.#moved(a.slice(0, 6));
    }
    getTransform() { return new DOMMatrix(this.#s.t); }
    resetTransform() { this.#moved([1, 0, 0, 1, 0, 0]); }

    beginPath() { forgetPath(this); const t = this.#s.t; if (t[0] !== 1 || t[1] || t[2] || t[3] !== 1 || t[4] || t[5]) pathOf(this).push(0, ...t); }
    #rule(p, rule) { return (p instanceof Path2D ? rule : p) === 'evenodd' ? 1 : 0; }
    fill(p, rule) { $.canvasDraw(this.#id, this.#how(), 0, this.#ink(this.#s.fill), this.#path(p), this.#rule(p, rule)); }
    stroke(p) { $.canvasDraw(this.#id, this.#how(), 1, this.#ink(this.#s.stroke), this.#path(p), this.#pen()); }
    clip(p, rule) { this.#s.clip = $.canvasClip(this.#id, this.#path(p), this.#rule(p, rule), this.#s.clip); }
    isPointInPath(p, x, y, rule) {
        if (!(p instanceof Path2D)) { rule = y; y = x; x = p; p = undefined; }
        const a = [x, y];
        return finite(a) && $.canvasInside(this.#id, this.#path(p), rule === 'evenodd' ? 1 : 0, a[0], a[1]);
    }
    isPointInStroke(p, x, y) {
        if (!(p instanceof Path2D)) { y = x; x = p; p = undefined; }
        const a = [x, y];
        return finite(a) && $.canvasInside(this.#id, this.#path(p), 0, a[0], a[1], this.#pen(), this.#s.t);
    }
    drawFocusIfNeeded() {}
    #rect(x, y, w, h) { const a = [x, y, w, h]; return finite(a) ? [0, ...this.#s.t, 1, a[0], a[1], 2, a[0] + a[2], a[1], 2, a[0] + a[2], a[1] + a[3], 2, a[0], a[1] + a[3], 4] : null; }
    fillRect(x, y, w, h) { const p = this.#rect(x, y, w, h); if (p && +w && +h) $.canvasDraw(this.#id, this.#how(), 0, this.#ink(this.#s.fill), p, 0); }
    strokeRect(x, y, w, h) { const p = this.#rect(x, y, w, h); if (p && (+w || +h)) $.canvasDraw(this.#id, this.#how(), 1, this.#ink(this.#s.stroke), p, this.#pen()); }
    clearRect(x, y, w, h) {
        const a = [x, y, w, h];
        if (!finite(a)) return;
        if (this.#opaque) { const how = this.#how(); how[6] = 1; how[7] = 0; how[10] = 0; $.canvasDraw(this.#id, how, 0, 255, this.#rect(...a), 0); } else $.canvasClear(this.#id, this.#how(), ...a);
    }

    createLinearGradient(...a) { if (a.length < 4 || !finite(a)) throw new TypeError("Failed to execute 'createLinearGradient' on 'CanvasRenderingContext2D': The provided double value is non-finite."); return makeGradient([0, a[0], a[1], a[2], a[3]]); }
    createRadialGradient(...a) {
        if (a.length < 6 || !finite(a)) throw new TypeError("Failed to execute 'createRadialGradient' on 'CanvasRenderingContext2D': The provided double value is non-finite.");
        if (a[2] < 0 || a[5] < 0) throw new DOMException(`The ${a[2] < 0 ? 'r0' : 'r1'} provided is less than 0.`, 'IndexSizeError');
        return makeGradient([1, ...a.slice(0, 6)]);
    }
    createConicGradient(...a) { if (a.length < 3 || !finite(a)) throw new TypeError("Failed to execute 'createConicGradient' on 'CanvasRenderingContext2D': The provided double value is non-finite."); return makeGradient([2, a[0], a[1], a[2]]); }
    createPattern(from, repeat) {
        repeat = repeat === null || repeat === '' ? 'repeat' : str(repeat);
        if (!['repeat', 'repeat-x', 'repeat-y', 'no-repeat'].includes(repeat)) throw new DOMException(`The provided type ('${repeat}') is not one of 'repeat', 'no-repeat', 'repeat-x', or 'repeat-y'.`, 'SyntaxError');
        const p = pictureOf(from);
        if (!p) return null;
        let id = p[0];
        if (!(from instanceof HTMLImageElement)) {
            // It stays as it is now, whatever is drawn there later.
            const c = unattached(p[1], p[2]);
            contextOf(c, '2d').drawImage(from, 0, 0);
            id = idOf(c);
        }
        return makePattern(id, repeat === 'repeat' || repeat === 'repeat-x', repeat === 'repeat' || repeat === 'repeat-y');
    }
    drawImage(o, ...a) {
        const p = pictureOf(o);
        if (a.length < 2 || a.length === 3) throw new TypeError(`Failed to execute 'drawImage' on 'CanvasRenderingContext2D': Valid arities are: [3, 5, 9], but ${a.length + 1} arguments provided.`);
        if (!p || !finite(a)) return;
        const [id, w, h] = p;
        let sx = 0, sy = 0, sw = w, sh = h, dx, dy, dw = w, dh = h;
        if (a.length >= 8) [sx, sy, sw, sh, dx, dy, dw, dh] = a; else { [dx, dy] = a; if (a.length >= 4) [, , dw, dh] = a; }
        if (sw < 0) { sx += sw; sw = -sw; }
        if (sh < 0) { sy += sh; sh = -sh; }
        if (dw < 0) { dx += dw; dw = -dw; }
        if (dh < 0) { dy += dh; dh = -dh; }
        // What is beyond the picture has nothing to show, and takes its share of the place away.
        const left = max(0, -sx), top = max(0, -sy), right = max(0, sx + sw - w), bottom = max(0, sy + sh - h);
        if (left || top || right || bottom) {
            const kx = dw / sw, ky = dh / sh;
            sx += left; sw -= left + right; dx += left * kx; dw -= (left + right) * kx;
            sy += top; sh -= top + bottom; dy += top * ky; dh -= (top + bottom) * ky;
        }
        if (sw > 0 && sh > 0 && dw > 0 && dh > 0) $.canvasDraw(this.#id, this.#how(), 3, id, w, sx, sy, sw, sh, dx, dy, dw, dh);
    }

    get font() { return this.#s.font; }
    set font(v) { const f = $.canvasFont(str(v)); if (f) this.#s.font = f; }
    get textAlign() { return this.#s.align; }
    set textAlign(v) { if (owns(aligns, v)) this.#s.align = str(v); }
    get textBaseline() { return this.#s.base; }
    set textBaseline(v) { if (owns(baselines, v)) this.#s.base = str(v); }
    get direction() { return this.#s.dir; }
    set direction(v) { if (v === 'ltr' || v === 'rtl' || v === 'inherit') this.#s.dir = v; }
    get letterSpacing() { return this.#s.spacingText; }
    set letterSpacing(v) { v = str(v); const m = /^(-?[\d.]+)(px|em)?$/.exec(v.trim()); if (m) { this.#s.spacing = m[1] * (m[2] === 'em' ? parseFloat(/([\d.]+)px/.exec(this.#s.font)[1]) : 1); this.#s.spacingText = v; } }
    get wordSpacing() { return this.#s.words; } set wordSpacing(v) { this.#s.words = str(v); }
    get fontKerning() { return this.#s.kerning; } set fontKerning(v) { this.#s.kerning = str(v); }
    get textRendering() { return this.#s.rendering; } set textRendering(v) { this.#s.rendering = str(v); }
    get fontStretch() { return this.#s.stretch; } set fontStretch(v) { this.#s.stretch = str(v); }
    get fontVariantCaps() { return this.#s.variant; } set fontVariantCaps(v) { this.#s.variant = str(v); }
    #rtl() { const s = this.#s; return s.dir === 'rtl' || s.dir === 'inherit' && this.#c.isConnected && getComputedStyle(this.#c).direction === 'rtl' ? 1 : 0; }
    // How much of the text is left of its place.
    #share(rtl) { const a = this.#s.align; return a === 'center' ? 0.5 : a === 'right' || a === (rtl ? 'start' : 'end') ? 1 : 0; }
    #text(ink, text, x, y, most, pen) {
        const a = [x, y], s = this.#s;
        if (!finite(a) || most !== undefined && !(+most > 0)) return;
        const rtl = this.#rtl();
        $.canvasDraw(this.#id, this.#how(), 2, this.#ink(ink), str(text), s.font, s.spacing, rtl, a[0], a[1], most === undefined || +most === Infinity ? 0 : +most, this.#share(rtl), baselines[s.base], pen);
    }
    fillText(text, x, y, most) { this.#text(this.#s.fill, text, x, y, most, 0); }
    strokeText(text, x, y, most) { this.#text(this.#s.stroke, text, x, y, most, this.#pen()); }
    measureText(text) {
        const s = this.#s, rtl = this.#rtl(), [width, left, right, up, down, ascent, descent, base] = $.canvasMeasure(str(text), s.font, s.spacing, rtl, baselines[s.base]);
        const away = width * this.#share(rtl);
        return assign(new TextMetrics(), {
            width, actualBoundingBoxLeft: away - left, actualBoundingBoxRight: right - away, actualBoundingBoxAscent: up, actualBoundingBoxDescent: down,
            fontBoundingBoxAscent: ascent - base, fontBoundingBoxDescent: descent + base, emHeightAscent: ascent - base, emHeightDescent: descent + base, alphabeticBaseline: -base, hangingBaseline: ascent * 0.8 - base, ideographicBaseline: -descent - base,
        });
    }

    createImageData(w, h) { return typeof w === 'object' ? new ImageData(w.width, w.height) : new ImageData(Math.abs(w), Math.abs(h)); }
    getImageData(x, y, w, h) {
        const a = [x, y, w, h];
        if (!finite(a)) throw new TypeError("Failed to execute 'getImageData' on 'CanvasRenderingContext2D': Value is not of type 'long'.");
        [x, y, w, h] = a.map(Math.trunc);
        if (!w || !h) throw sizeError(w ? 'source height' : 'source width');
        if (w < 0) { x += w; w = -w; }
        if (h < 0) { y += h; h = -h; }
        const bytes = $.canvasRead(this.#id, x, y, w, h);
        if (!bytes) throw new DOMException("Failed to execute 'getImageData' on 'CanvasRenderingContext2D': The canvas has been tainted by cross-origin data.", 'SecurityError');
        return new ImageData(clamped(bytes), w, h);
    }
    putImageData(d, x, y, px = 0, py = 0, pw = d.width, ph = d.height) {
        if (!(d instanceof ImageData)) throw new TypeError("Failed to execute 'putImageData' on 'CanvasRenderingContext2D': parameter 1 is not of type 'ImageData'.");
        const a = [x, y, px, py, pw, ph].map((v) => Math.trunc(+v) || 0);
        if (a[4] < 0) { a[2] += a[4]; a[4] = -a[4]; }
        if (a[5] < 0) { a[3] += a[5]; a[5] = -a[5]; }
        $.canvasWrite(this.#id, d.data, d.width, d.height, ...a);
    }
}
const makeContext = CanvasRenderingContext2D.make;
delete CanvasRenderingContext2D.make;
function contextOf(c, kind, o, owner) {
    kind = str(kind);
    const known = contexts.get(c);
    if (known) return known[0] === kind ? known[1] : null;
    const made = kind === '2d' ? makeContext(c, o, owner) : kind === 'bitmaprenderer' ? new ImageBitmapRenderingContext(c, owner) : null;
    if (made) contexts.set(c, [kind, made]);
    return made;
}
const emptied = (c) => { $.canvasReset(idOf(c)); const known = contexts.get(c); if (known && known[0] === '2d') resetContext(known[1]); };
class ImageBitmapRenderingContext {
    #c; #owner;
    constructor(c, owner) { if (!(c instanceof HTMLCanvasElement)) throw new TypeError('Illegal constructor'); this.#c = c; this.#owner = owner; }
    get canvas() { return this.#owner || this.#c; }
    transferFromImageBitmap(b) {
        emptied(this.#c);
        if (!b) return;
        this.#c.width = b.width; this.#c.height = b.height;
        makeContext(this.#c).drawImage(b, 0, 0);
        b.close();
    }
}
class HTMLCanvasElement extends HTMLElement {
    get width() { return $.canvasSize(idOf(this))[0]; }
    set width(v) { this.setAttribute('width', v >>> 0); }
    get height() { return $.canvasSize(idOf(this))[1]; }
    set height(v) { this.setAttribute('height', v >>> 0); }
    // Any new size empties it, even if it is the old one.
    setAttribute(k, v) { super.setAttribute(k, v); if (/^(width|height)$/i.test(k)) emptied(this); }
    removeAttribute(k) { super.removeAttribute(k); if (/^(width|height)$/i.test(k)) emptied(this); }
    getContext(kind, o) { return contextOf(this, kind, o); }
    #file(type, quality) {
        const jpeg = lower(type) === 'image/jpeg', good = typeof quality === 'number' && quality >= 0 && quality <= 1 ? quality : 0.92;
        const bytes = $.canvasFile(idOf(this), jpeg ? 1 : 0, good);
        if (bytes === false) throw new DOMException('Tainted canvases may not be exported.', 'SecurityError');
        return [jpeg ? 'image/jpeg' : 'image/png', bytes];
    }
    toDataURL(type, quality) { const [kind, bytes] = this.#file(type, quality); return bytes ? $.dataUrl(kind, bytes) : 'data:,'; }
    toBlob(f, type, quality) { const [kind, bytes] = this.#file(type, quality); G.setTimeout(f, 0, bytes ? new Blob([bytes], { type: kind }) : null); }
    transferControlToOffscreen() { return new OffscreenCanvas(this); }
}
kind(HTMLCanvasElement, 'canvas');
async function createImageBitmap(from, ...a) {
    const o = Object(a.length === 1 || a.length === 5 ? a.pop() : undefined);
    if (from instanceof Blob) {
        const i = new Image();
        i.src = $.dataUrl(from.type, bytesOf(from));
        try { await i.decode(); } catch (e) { throw new DOMException('The source image could not be decoded.', 'InvalidStateError'); }
        from = i;
    } else if (from instanceof ImageData) {
        const c = unattached(from.width, from.height);
        contextOf(c, '2d').putImageData(from, 0, 0);
        from = c;
    }
    const p = pictureOf(from);
    if (!p) throw new DOMException('The provided image has not loaded.', 'InvalidStateError');
    let [x, y, w, h] = a.length ? a.map((v) => Math.trunc(+v) || 0) : [0, 0, p[1], p[2]];
    if (!w || !h) throw new RangeError(`The crop rect ${w ? 'height' : 'width'} is 0.`);
    if (w < 0) { x += w; w = -w; }
    if (h < 0) { y += h; h = -h; }
    const wide = o.resizeWidth || (o.resizeHeight ? Math.ceil(w * o.resizeHeight / h) : w), high = o.resizeHeight || (o.resizeWidth ? Math.ceil(h * o.resizeWidth / w) : h);
    const c = unattached(wide, high), to = contextOf(c, '2d');
    if (o.imageOrientation === 'flipY') to.setTransform(1, 0, 0, -1, 0, high);
    if (o.resizeQuality === 'pixelated') to.imageSmoothingEnabled = false;
    to.drawImage(from, x, y, w, h, 0, 0, wide, high);
    return makeBitmap(c);
}
expose({ Path2D, CanvasGradient, CanvasPattern, TextMetrics, ImageData, ImageBitmap, OffscreenCanvas, CanvasRenderingContext2D, ImageBitmapRenderingContext });
hide(G, { createImageBitmap });
class TextTrack extends EventTarget {
    constructor(e) { super(); this.kind = e && e.getAttribute('kind') || 'subtitles'; this.label = e && e.getAttribute('label') || ''; this.language = e && e.getAttribute('srclang') || ''; this.id = ''; this.mode = 'disabled'; this.cues = null; this.activeCues = null; }
    addCue() {} removeCue() {}
}
class HTMLTrackElement extends HTMLElement {
    #track;
    get track() { return this.#track ||= new TextTrack(this); }
    get readyState() { return 0; }
}
define(HTMLTrackElement, 'kind srclang label', 'src', 'default');
kind(HTMLTrackElement, 'track');
class TimeRanges {
    #all;
    constructor(all = []) { this.#all = all; }
    get length() { return this.#all.length / 2; }
    #at(i, end) { i >>>= 0; if (i >= this.length) throw new DOMException('The index provided is out of range.', 'IndexSizeError'); return this.#all[i * 2 + end]; }
    start(i) { return this.#at(i, 0); }
    end(i) { return this.#at(i, 1); }
}
class MediaError {
    constructor(code, message) { assign(this, { code, message }); }
}
assign(MediaError.prototype, { MEDIA_ERR_ABORTED: 1, MEDIA_ERR_NETWORK: 2, MEDIA_ERR_DECODE: 3, MEDIA_ERR_SRC_NOT_SUPPORTED: 4 });
/// Media sources by the addresses they were given.
const filmSources = new Map();
/// Whether someone has done something on the page yet; before that, it has to be quiet.
let touched = false;
const canPlay = (type, pieces) => {
    // Windows decodes nothing bigger.
    if (/(width|height)=(\d+)/i.test(type) && [...type.matchAll(/(?:width|height)=(\d+)/gi)].some((m) => +m[1] > 4096)) return '';
    return $.mediaCanPlay(type, pieces);
};
let tellMedia, attachMedia;
class HTMLMediaElement extends HTMLElement {
    // `#ticket` counts what was loaded, so that late news of something else can be told apart.
    #ticket = 0; #open = false; #lazy = null; #paused = true; #ended = false; #ready = 0; #network = 0; #duration = NaN; #size = [0, 0]; #error = null; #first = true;
    #rate = 1; #usual = 1; #volume = 1; #muted; #pitch = true; #auto = true; #seeking = false; #to = 0; #promises = []; #source = null; #object = null; #address = ''; #next = null; #played = []; #last = 0; #frames = [];
    static {
        tellMedia = (e, what, args) => e.#hear(what, args);
        attachMedia = { duration(e, d) { if (d !== e.#duration) { e.#duration = d; if (e.#ready) fire(e, 'durationchange'); } }, load(e) { e.#begin(); }, fail(e, code, why) { e.#fail(code, why); } };
    }
    get textTracks() { return assign(new EventTarget(), [...this.children].filter((e) => e instanceof HTMLTrackElement).map((e) => e.track), { length: this.querySelectorAll(':scope > track').length }); }
    addTextTrack() { return new TextTrack(null); }
    get paused() { return this.#paused; }
    get ended() { return this.#ended; }
    get duration() { return this.#duration; }
    get readyState() { return this.#ready; }
    get networkState() { return this.#network; }
    get error() { return this.#error; }
    get seeking() { return this.#seeking; }
    get currentSrc() { return this.#address; }
    get buffered() { return new TimeRanges(this.#open ? $.mediaBuffered(idOf(this)) : []); }
    get played() { return new TimeRanges(this.#played.flat()); }
    get seekable() {
        if (!this.#ready) return new TimeRanges();
        const b = this.buffered, end = this.#duration < Infinity ? this.#duration : b.length ? b.end(b.length - 1) : 0;
        return new TimeRanges(end > 0 ? [0, end] : []);
    }
    get currentTime() {
        if (!this.#ready || this.#seeking) return this.#to;
        const at = $.mediaPlace(idOf(this));
        return this.#duration < at ? this.#duration : at;
    }
    set currentTime(v) {
        v = +v;
        if (!Number.isFinite(v)) throw new TypeError("Failed to set the 'currentTime' property on 'HTMLMediaElement': The provided double value is non-finite.");
        if (!this.#ready) { this.#to = max(v, 0); return; }
        this.#seek(v);
    }
    fastSeek(v) { this.currentTime = v; }
    get volume() { return this.#volume; }
    set volume(v) {
        v = +v;
        if (!(v >= 0 && v <= 1)) throw new DOMException(`The volume provided (${v}) is outside the range [0, 1].`, 'IndexSizeError');
        if (v !== this.#volume) this.#volume = v, this.#loud();
    }
    get muted() { return this.#muted ?? this.hasAttribute('muted'); }
    set muted(v) { v = !!v; if (v !== this.muted) this.#muted = v, this.#loud(); else this.#muted = v; }
    get playbackRate() { return this.#rate; }
    set playbackRate(v) {
        v = +v;
        if (v !== 0 && !(v >= 0.0625 && v <= 16)) throw new DOMException(`The provided playback rate (${v}) is not in the supported playback range.`, 'NotSupportedError');
        if (v === this.#rate) return;
        this.#rate = v;
        this.#speed();
        this.#soon('ratechange');
    }
    get defaultPlaybackRate() { return this.#usual; }
    set defaultPlaybackRate(v) { if (+v !== this.#usual) this.#usual = +v, this.#soon('ratechange'); }
    get preservesPitch() { return this.#pitch; }
    set preservesPitch(v) { this.#pitch = !!v; this.#speed(); }
    get srcObject() { return this.#object; }
    set srcObject(v) {
        if (v !== null && !(v instanceof MediaSource)) throw new TypeError("Failed to set the 'srcObject' property on 'HTMLMediaElement': The provided value is not of type '(MediaSourceHandle or MediaStream)'.");
        this.#object = v;
        this.#begin();
    }
    canPlayType(type) { return canPlay(str(type), false); }
    load() { this.#begin(); }
    play() {
        if (this.#error && this.#error.code === 4) return Promise.reject(new DOMException('The element has no supported sources.', 'NotSupportedError'));
        if (!this.#mayPlay()) return Promise.reject(new DOMException("play() failed because the user didn't interact with the document first.", 'NotAllowedError'));
        const promise = new Promise((resolve, reject) => { this.#promises.push([resolve, reject]); });
        if (!this.#network) this.#begin();
        this.#start();
        return promise;
    }
    pause() {
        if (!this.#network) this.#begin();
        this.#auto = false;
        if (this.#paused) return;
        this.#paused = true;
        this.#note();
        if (this.#open) $.mediaPlay(idOf(this), false);
        this.#soon('timeupdate');
        this.#soon('pause');
        this.#refuse('The play() request was interrupted by a call to pause().', 'AbortError');
    }
    #soon(type) { const t = this.#ticket; later(() => { if (t === this.#ticket) fire(this, type); }); }
    #refuse(why, name) { for (const [, reject] of this.#promises.splice(0)) reject(new DOMException(why, name)); }
    #begun() { this.#soon('playing'); for (const [resolve] of this.#promises.splice(0)) resolve(); }
    #mayPlay() { return gesture || touched || this.muted || !this.#volume || this.#address === location.href; }
    #loud() {
        if (this.#open) $.mediaVolume(idOf(this), this.#volume, this.muted);
        this.#soon('volumechange');
        // Whoever was let play because nobody could hear it has to stop now.
        if (!this.#paused && !this.#mayPlay()) this.pause();
    }
    #speed() {
        if (!this.#open) return;
        if (this.#rate) $.mediaSpeed(idOf(this), this.#rate, this.#pitch);
        $.mediaPlay(idOf(this), !this.#paused && this.#rate > 0);
    }
    #start() {
        this.#auto = false;
        if (this.#ended) this.#seek(0);
        if (this.#lazy) { const go = this.#lazy; this.#lazy = null; go(); }
        if (this.#paused) {
            this.#paused = false;
            this.#last = this.currentTime;
            this.#soon('play');
            if (this.#ready >= 3) this.#begun(); else this.#soon('waiting');
        } else if (this.#ready >= 3) this.#begun();
        if (this.#open) $.mediaPlay(idOf(this), this.#rate > 0);
    }
    #seek(v) {
        this.#note();
        const end = this.#duration;
        this.#to = this.#last = max(0, v > end ? end : v);
        this.#seeking = true;
        this.#ended = false;
        $.mediaSeek(idOf(this), this.#to);
        this.#soon('seeking');
    }
    /// Remembers what has been played.
    #note() {
        const at = this.currentTime, from = this.#last;
        this.#last = at;
        if (this.#seeking || !(at > from)) return;
        const all = [...this.#played, [from, at]].sort((a, b) => a[0] - b[0]);
        this.#played = [];
        for (const r of all) {
            const before = this.#played[this.#played.length - 1];
            if (before && r[0] <= before[1] + 0.01) before[1] = max(before[1], r[1]); else this.#played.push(r);
        }
    }
    #begin() {
        this.#ticket++;
        if (this.#open) $.mediaClose(idOf(this)), this.#open = false;
        if (this.#source) this.#source._attach(null), this.#source = null;
        this.#refuse('The play() request was interrupted by a new load request.', 'AbortError');
        if (this.#network) {
            later(() => fire(this, 'emptied'));
            this.#paused = true;
            this.#to = 0;
        }
        [this.#ready, this.#network, this.#duration, this.#size, this.#error, this.#first, this.#auto, this.#seeking, this.#ended, this.#last, this.#played, this.#lazy, this.#next, this.#address] = [0, 3, NaN, [0, 0], null, true, true, false, false, 0, [], null, null, ''];
        this.#rate = this.#usual;
        const t = this.#ticket;
        // Scripts often do more before they are done.
        later(() => { if (t === this.#ticket) this.#choose(); });
    }
    #choose() {
        const own = this.getAttribute('src');
        if (this.#object || own !== null) {
            this.#network = 2;
            fire(this, 'loadstart');
            if (own === '' && !this.#object) return this.#fail(4, 'MEDIA_ELEMENT_ERROR: Empty src attribute');
            return this.#take(this.#object || resolve(own));
        }
        const all = [...this.children].filter((e) => e.localName === 'source');
        if (!all.length) { this.#network = 0; return; }
        this.#network = 2;
        fire(this, 'loadstart');
        const next = () => {
            const s = all.shift();
            if (!s) {
                this.#next = null;
                this.#network = 3;
                return this.#refuse('The element has no supported sources.', 'NotSupportedError');
            }
            this.#next = () => { fire(s, 'error'); next(); };
            const src = s.getAttribute('src'), type = s.getAttribute('type');
            if (!src || type && !canPlay(type, false)) return this.#next();
            this.#take(resolve(src));
        };
        next();
    }
    #take(what) {
        const source = typeof what === 'string' ? filmSources.get(what) : what;
        this.#address = typeof what === 'string' ? what : '';
        if (!source && /^blob:/.test(what)) return this.#fail(4, 'MEDIA_ELEMENT_ERROR: Media load rejected by URL safety check');
        const go = () => {
            this.#network = 2;
            if (source && source.readyState !== 'closed' || !$.mediaOpen(idOf(this), source ? null : what, this.hasAttribute('crossorigin'))) return this.#fail(4, 'MEDIA_ELEMENT_ERROR: Format error');
            this.#open = true;
            $.mediaVolume(idOf(this), this.#volume, this.muted);
            this.#speed();
            if (source) this.#source = source, source._attach(this);
        };
        if (!source && this.preload === 'none' && this.#paused && !this.autoplay) {
            this.#network = 1;
            this.#lazy = go;
            this.#soon('suspend');
        } else go();
    }
    #fail(code, why) {
        if (this.#open) $.mediaClose(idOf(this)), this.#open = false;
        if (!this.#ready && this.#next) return this.#next();
        this.#error = new MediaError(this.#ready ? code : 4, why);
        this.#network = this.#ready ? 1 : 3;
        if (this.#source) this.#source._attach(null), this.#source = null;
        fire(this, 'error');
        this.#refuse(this.#ready ? why : 'Failed to load because no supported source was found.', this.#ready ? 'AbortError' : 'NotSupportedError');
    }
    #hear(what, args) {
        if (what === 'found') {
            if (!this.#network && (this.#object || this.hasAttribute('src') || this.querySelector(':scope > source'))) this.#begin();
            return;
        }
        if (what === 'gone') return this.pause();
        if (!this.#open) return;
        switch (what) {
        case 'known': {
            let [duration, w, h] = args;
            if (this.#source) duration = this.#source._known(duration);
            const other = duration !== this.#duration && !(isNaN(duration) && isNaN(this.#duration)), size = w !== this.#size[0] || h !== this.#size[1];
            this.#duration = duration;
            this.#size = [w, h];
            const first = !this.#ready;
            if (first) this.#ready = 1;
            if (other) fire(this, 'durationchange');
            if (size && w) fire(this, 'resize');
            if (!first) return;
            const to = this.#to;
            fire(this, 'loadedmetadata');
            if (to > 0 && !this.#seeking) this.#seek(to);
            return;
        }
        case 'ready': {
            const old = this.#ready, now = max(args[0], 1), t = this.#ticket;
            this.#ready = now;
            const tell = (type) => { if (t === this.#ticket) fire(this, type); };
            if (now >= 2 && this.#first) this.#first = false, tell('loadeddata');
            if (now < 3 && old >= 3 && !this.#paused && !this.#ended && !this.#seeking) tell('timeupdate'), tell('waiting');
            if (now >= 3 && old < 3) {
                tell('canplay');
                if (!this.#paused && t === this.#ticket) this.#begun();
            }
            if (now === 4 && old < 4) {
                tell('canplaythrough');
                if (t === this.#ticket && this.#auto && this.#paused && this.autoplay && this.isConnected && this.#mayPlay()) this.#start();
            }
            return;
        }
        case 'sought':
            if (!this.#seeking) return;
            this.#seeking = false;
            fire(this, 'timeupdate');
            return void fire(this, 'seeked');
        case 'time': this.#note(); return void fire(this, 'timeupdate');
        case 'ended':
            this.#note();
            if (this.loop) { this.#seek(0); return $.mediaPlay(idOf(this), true); }
            this.#ended = true;
            fire(this, 'timeupdate');
            if (!this.#paused) this.#paused = true, fire(this, 'pause');
            return void fire(this, 'ended');
        case 'progress': return void fire(this, 'progress');
        case 'added': return this.#source && this.#source._added(...args);
        case 'failed': return this.#fail(3, args[0]);
        case 'frame': {
            const at = now(), [mediaTime, width, height] = args, counts = $.mediaCounts(idOf(this));
            for (const [, f] of this.#frames.splice(0)) guard(() => f(at, { presentationTime: at, expectedDisplayTime: at + 16, width, height, mediaTime, presentedFrames: counts[0], processingDuration: 0 }));
        }
        }
    }
    /// What a click on the controls does.
    static _clicked(e, x, y) {
        const box = e.getBoundingClientRect();
        x -= box.left; y -= box.top;
        const bar = y >= box.height - 40;
        if (bar && x >= box.width - 36) e.muted = !e.muted;
        else if (bar && x >= 122 && x <= box.width - 38) { if (e.#duration < Infinity) e.currentTime = min(max((x - 130) / (box.width - 174), 0), 1) * e.#duration; }
        else if (!bar || x < 36) { if (e.#paused) e.play().catch(() => {}); else e.pause(); }
    }
    static _size(e) { return e.#size; }
    static _frame(e, f) { const id = ++count; e.#frames.push([id, f]); if (e.#open) $.mediaFrames(idOf(e)); return id; }
    static _noFrame(e, id) { e.#frames = e.#frames.filter((f) => f[0] !== id); }
    static _counts(e) { return e.#open ? $.mediaCounts(idOf(e)) : [0, 0]; }
}
const { _clicked: filmClicked, _size: filmSize, _frame: filmFrame, _noFrame: filmNoFrame, _counts: filmCounts } = HTMLMediaElement;
for (const n of ['_clicked', '_size', '_frame', '_noFrame', '_counts']) delete HTMLMediaElement[n];
for (const [i, n] of ['HAVE_NOTHING', 'HAVE_METADATA', 'HAVE_CURRENT_DATA', 'HAVE_FUTURE_DATA', 'HAVE_ENOUGH_DATA'].entries()) HTMLMediaElement[n] = HTMLMediaElement.prototype[n] = i;
for (const [i, n] of ['NETWORK_EMPTY', 'NETWORK_IDLE', 'NETWORK_LOADING', 'NETWORK_NO_SOURCE'].entries()) HTMLMediaElement[n] = HTMLMediaElement.prototype[n] = i;
define(HTMLMediaElement, 'preload crossOrigin', 'src', 'autoplay loop controls defaultMuted:muted playsInline');
kind(HTMLMediaElement, '-');
class HTMLVideoElement extends HTMLMediaElement {
    get videoWidth() { return filmSize(this)[0]; }
    get videoHeight() { return filmSize(this)[1]; }
    getVideoPlaybackQuality() { const [shown, dropped] = filmCounts(this); return { creationTime: now(), totalVideoFrames: shown + dropped, droppedVideoFrames: dropped, corruptedVideoFrames: 0 }; }
    requestVideoFrameCallback(f) { return filmFrame(this, f); }
    cancelVideoFrameCallback(id) { filmNoFrame(this, id); }
}
define(HTMLVideoElement, '', 'poster', '', 'width height');
kind(HTMLVideoElement, 'video');
class HTMLAudioElement extends HTMLMediaElement {}
kind(HTMLAudioElement, 'audio');
function Audio(src) { const e = document.createElement('audio'); e.preload = 'auto'; if (src !== undefined) e.src = src; return e; }
Audio.prototype = HTMLAudioElement.prototype;

const badState = (why) => new DOMException(why, 'InvalidStateError');
class SourceBufferList extends EventTarget {
    #all = [];
    get length() { return this.#all.length; }
    [Symbol.iterator]() { return this.#all[Symbol.iterator](); }
    static { SourceBufferList._change = (l, b, on) => {
        for (let i = 0; i < l.#all.length; i++) delete l[i];
        if (on) l.#all.push(b); else l.#all = l.#all.filter((o) => o !== b);
        assign(l, l.#all);
        later(() => fire(l, on ? 'addsourcebuffer' : 'removesourcebuffer'));
    }; }
}
const changeList = SourceBufferList._change;
delete SourceBufferList._change;
onEvents(SourceBufferList.prototype, 'addsourcebuffer removesourcebuffer');
let newBuffer;
class SourceBuffer extends EventTarget {
    // `#due` says for each thing the player has yet to do whether anyone still waits for it.
    #owner; #n; #due = []; #offset = 0; #from = 0; #to = Infinity; #mode = 'segments';
    constructor(owner, n) { super(); if (owner !== newBuffer) throw new TypeError('Illegal constructor'); this.#owner = owner; this.#n = n; }
    get updating() { return this.#due.some((d) => d.on); }
    get mode() { return this.#mode; }
    set mode(v) { this.#free(); if (v === 'segments' || v === 'sequence') this.#mode = v; }
    get buffered() { this.#here(); return new TimeRanges($.mediaBuffered(idOf(this.#owner._element), this.#n)); }
    get timestampOffset() { return this.#offset; }
    set timestampOffset(v) { this.#free(); this.#offset = +v; this.#window(); }
    get appendWindowStart() { return this.#from; }
    set appendWindowStart(v) { this.#free(); if (!(v >= 0 && v < this.#to)) throw new TypeError('The value is not a time before the end of the window.'); this.#from = +v; this.#window(); }
    get appendWindowEnd() { return this.#to; }
    set appendWindowEnd(v) { this.#free(); if (!(v > this.#from)) throw new TypeError('The value is not a time after the start of the window.'); this.#to = +v; this.#window(); }
    appendBuffer(data) {
        this.#free();
        if (!(data instanceof ArrayBuffer || ArrayBuffer.isView(data))) throw new TypeError("Failed to execute 'appendBuffer' on 'SourceBuffer': The provided value is not of type '(ArrayBuffer or ArrayBufferView)'.");
        const e = this.#owner._element;
        if (e.error) throw badState('The HTMLMediaElement.error attribute is not null.');
        this.#owner._reopen();
        const bytes = $.bytes(data);
        this.#wait();
        $.mediaAppend(idOf(e), this.#n, bytes);
    }
    remove(from, to) {
        this.#free();
        if (!(from >= 0) || from > this.#owner.duration || !(to > from)) throw new TypeError("Failed to execute 'remove' on 'SourceBuffer': The range is not valid.");
        this.#owner._reopen();
        this.#wait();
        $.mediaRemove(idOf(this.#owner._element), this.#n, +from, +to);
    }
    abort() {
        this.#here();
        if (this.#owner.readyState !== 'open') throw badState("The parent media source's 'readyState' is not 'open'.");
        const was = this.updating;
        for (const d of this.#due) d.on = false;
        $.mediaResetSource(idOf(this.#owner._element), this.#n);
        this.#from = 0;
        this.#to = Infinity;
        this.#window();
        if (was) later(() => { fire(this, 'abort'); fire(this, 'updateend'); });
    }
    changeType(type) {
        this.#free();
        if (!MediaSource.isTypeSupported(type)) throw new DOMException('The type is not supported.', 'NotSupportedError');
        this.#owner._reopen();
        $.mediaResetSource(idOf(this.#owner._element), this.#n);
    }
    #here() { if (!this.#owner) throw badState('This SourceBuffer has been removed from the parent media source.'); }
    #free() { this.#here(); if (this.updating) throw badState("This SourceBuffer is still processing an 'appendBuffer' or 'remove' operation."); }
    #window() { $.mediaWindow(idOf(this.#owner._element), this.#n, this.#offset, this.#from, this.#to); }
    #wait() { const d = { on: true }; this.#due.push(d); later(() => { if (d.on) fire(this, 'updatestart'); }); }
    static {
        SourceBuffer._done = (b, well) => {
            const d = b.#due.shift();
            if (!d || !d.on || !b.#owner) return;
            const owner = b.#owner;
            // What comes next must not see it as still busy.
            later(() => { fire(b, well ? 'update' : 'error'); fire(b, 'updateend'); if (!well && owner.readyState === 'open') owner.endOfStream('decode'); });
        };
        SourceBuffer._number = (b) => b.#n;
        SourceBuffer._drop = (b) => { const was = b.updating; b.#due = []; b.#owner = null; if (was) later(() => { fire(b, 'abort'); fire(b, 'updateend'); }); };
    }
}
const { _done: bufferDone, _number: bufferNumber, _drop: dropBuffer } = SourceBuffer;
for (const n of ['_done', '_number', '_drop']) delete SourceBuffer[n];
onEvents(SourceBuffer.prototype, 'updatestart update updateend error abort');
class MediaSource extends EventTarget {
    #state = 'closed'; #duration = NaN; #buffers = new SourceBufferList(); #active = new SourceBufferList(); #element = null;
    static isTypeSupported(type) { return canPlay(str(type), true) === 'probably'; }
    static get canConstructInDedicatedWorker() { return false; }
    get readyState() { return this.#state; }
    get sourceBuffers() { return this.#buffers; }
    get activeSourceBuffers() { return this.#active; }
    get duration() { return this.#state === 'closed' ? NaN : this.#duration; }
    set duration(v) {
        v = +v;
        if (!(v >= 0)) throw new TypeError("Failed to set the 'duration' property on 'MediaSource': The value provided is not a valid duration.");
        this.#still();
        if (v === this.#duration) return;
        this.#duration = v;
        $.mediaDuration(idOf(this.#element), v);
        attachMedia.duration(this.#element, v);
    }
    addSourceBuffer(type) {
        type = str(type);
        if (!type) throw new TypeError("Failed to execute 'addSourceBuffer' on 'MediaSource': The type provided is empty.");
        if (!MediaSource.isTypeSupported(type)) throw new DOMException(`The type provided ('${type}') is unsupported.`, 'NotSupportedError');
        if (this.#state !== 'open') throw badState("The MediaSource's readyState is not 'open'.");
        const n = $.mediaSource(idOf(this.#element));
        if (n < 0 || n > 15) throw new DOMException('This MediaSource has reached the limit of SourceBuffer objects it can handle.', 'QuotaExceededError');
        newBuffer = this;
        const b = new SourceBuffer(this, n);
        newBuffer = undefined;
        changeList(this.#buffers, b, true);
        changeList(this.#active, b, true);
        return b;
    }
    removeSourceBuffer(b) {
        if (![...this.#buffers].includes(b)) throw new DOMException("The SourceBuffer provided is not contained in this MediaSource.", 'NotFoundError');
        $.mediaDropSource(idOf(this.#element), bufferNumber(b));
        dropBuffer(b);
        changeList(this.#buffers, b, false);
        changeList(this.#active, b, false);
    }
    endOfStream(why) {
        this.#still();
        this.#state = 'ended';
        later(() => fire(this, 'sourceended'));
        if (why) return attachMedia.fail(this.#element, why === 'network' ? 2 : 3, 'The source has ended with an error.');
        const all = $.mediaBuffered(idOf(this.#element)), end = [...this.#buffers].reduce((m, b) => { const r = b.buffered; return r.length ? max(m, r.end(r.length - 1)) : m; }, all.length ? all[all.length - 1] : 0);
        if (end !== this.#duration && end > 0) this.#duration = end, $.mediaDuration(idOf(this.#element), end), attachMedia.duration(this.#element, end);
        $.mediaEnd(idOf(this.#element), true);
    }
    setLiveSeekableRange() {}
    clearLiveSeekableRange() {}
    #still() {
        if (this.#state !== 'open') throw badState("The MediaSource's readyState is not 'open'.");
        if ([...this.#buffers].some((b) => b.updating)) throw badState("The 'updating' attribute is true on one or more of this MediaSource's SourceBuffers.");
    }
    get _element() { return this.#element; }
    _attach(e) {
        if (!e) {
            for (const b of [...this.#buffers]) dropBuffer(b), changeList(this.#buffers, b, false), changeList(this.#active, b, false);
            this.#state = 'closed';
            this.#element = null;
            return void later(() => fire(this, 'sourceclose'));
        }
        this.#element = e;
        this.#state = 'open';
        this.#duration = NaN;
        later(() => { if (this.#element === e) fire(this, 'sourceopen'); });
    }
    _reopen() { if (this.#state === 'ended') this.#state = 'open', $.mediaEnd(idOf(this.#element), false), later(() => fire(this, 'sourceopen')); }
    _known(duration) {
        if (isNaN(this.#duration)) this.#duration = duration > 0 ? duration : Infinity;
        $.mediaDuration(idOf(this.#element), this.#duration);
        return this.#duration;
    }
    _added(n, well) { for (const b of this.#buffers) if (bufferNumber(b) === n) return bufferDone(b, well); }
}
onEvents(MediaSource.prototype, 'sourceopen sourceended sourceclose');
class HTMLDetailsElement extends HTMLElement {
    get open() { return this.hasAttribute('open'); }
    set open(v) { if (!!v !== this.open) this.toggleAttribute('open', !!v), later(() => fire(this, 'toggle')); }
}
kind(HTMLDetailsElement, 'details');
class HTMLDialogElement extends HTMLElement {
    get open() { return this.hasAttribute('open'); }
    set open(v) { this.toggleAttribute('open', !!v); }
    show() { this.open = true; }
    showModal() { this.open = true; }
    close(v) { if (v !== undefined) this.returnValue = str(v); if (this.open) this.open = false, later(() => fire(this, 'close')); }
}
HTMLDialogElement.prototype.returnValue = '';
kind(HTMLDialogElement, 'dialog');

class HTMLTableElement extends HTMLElement {
    get tBodies() { return live(this, 'tBodies', HTMLCollection, () => $.query(idOf(this), ':scope > tbody', true)); }
    get rows() { return live(this, 'rows', HTMLCollection, () => $.query(idOf(this), ':scope > thead > tr, :scope > tbody > tr, :scope > tr, :scope > tfoot > tr', true)); }
    get tHead() { return this.querySelector(':scope > thead'); }
    get tFoot() { return this.querySelector(':scope > tfoot'); }
    get caption() { return this.querySelector(':scope > caption'); }
    createTHead() { return this.tHead || insert(this, document.createElement('thead'), this.firstChild); }
    createTFoot() { return this.tFoot || insert(this, document.createElement('tfoot'), null); }
    createTBody() { return insert(this, document.createElement('tbody'), null); }
    createCaption() { return this.caption || insert(this, document.createElement('caption'), this.firstChild); }
    insertRow(i = -1) {
        const rows = this.rows, row = document.createElement('tr'), before = i >= 0 && i < rows.length ? rows[i] : null;
        return before ? insert(before.parentNode, row, before) : insert(rows.length ? rows[rows.length - 1].parentNode : this.tBodies[0] || this.createTBody(), row, null);
    }
    deleteRow(i) { const r = this.rows[i < 0 ? this.rows.length - 1 : i]; if (r) remove(r); }
}
kind(HTMLTableElement, 'table');
class HTMLTableSectionElement extends HTMLElement {
    get rows() { return live(this, 'rows', HTMLCollection, () => $.query(idOf(this), ':scope > tr', true)); }
    insertRow(i = -1) { return insert(this, document.createElement('tr'), i >= 0 && this.rows[i] || null); }
    deleteRow(i) { const r = this.rows[i < 0 ? this.rows.length - 1 : i]; if (r) remove(r); }
}
kind(HTMLTableSectionElement, 'tbody thead tfoot');
class HTMLTableRowElement extends HTMLElement {
    get cells() { return live(this, 'cells', HTMLCollection, () => $.query(idOf(this), ':scope > td, :scope > th', true)); }
    get rowIndex() { const t = this.closest('table'); return t ? [...t.rows].indexOf(this) : -1; }
    get sectionRowIndex() { return this.parentNode ? [...this.parentNode.children].indexOf(this) : -1; }
    insertCell(i = -1) { return insert(this, document.createElement('td'), i >= 0 && this.cells[i] || null); }
    deleteCell(i) { const c = this.cells[i < 0 ? this.cells.length - 1 : i]; if (c) remove(c); }
}
kind(HTMLTableRowElement, 'tr');
class HTMLTableCellElement extends HTMLElement {
    get cellIndex() { return this.parentNode ? [...this.parentNode.children].indexOf(this) : -1; }
    get colSpan() { return parseInt(this.getAttribute('colspan')) || 1; }
    set colSpan(v) { this.setAttribute('colspan', v); }
    get rowSpan() { return parseInt(this.getAttribute('rowspan')) || 1; }
    set rowSpan(v) { this.setAttribute('rowspan', v); }
}
kind(HTMLTableCellElement, 'td th');

// Forms

class ValidityState {}
const validity = {
    get validity() { const v = new ValidityState(), ok = this.checkable && !messages.get(this) ? $.valid(idOf(this)) : !messages.get(this); return assign(v, { valid: ok, valueMissing: !ok && this.hasAttribute('required') && this.value === '', customError: !!messages.get(this), typeMismatch: false, patternMismatch: false, tooLong: false, tooShort: false, rangeUnderflow: false, rangeOverflow: false, stepMismatch: false, badInput: false }); },
    get checkable() { return true; },
    get validationMessage() { return messages.get(this) || (this.validity.valid ? '' : 'Please fill out this field correctly.'); },
    get willValidate() { return !$.disabled(idOf(this)); },
    checkValidity() { const ok = this.validity.valid; if (!ok) fire(this, 'invalid', { cancelable: true }); return ok; },
    reportValidity() { return this.checkValidity(); },
    setCustomValidity(m) { messages.set(this, str(m)); },
    get form() { return wrap($.formOf(idOf(this))); },
    get labels() { return fixed(wrapAll($.labels(idOf(this)))); },
};
const messages = new WeakMap();
/// Which part of a field is selected; there, places count letters as scripts do.
const selection = {
    get selectionStart() { return $.selection(idOf(this))[0]; },
    set selectionStart(v) { $.select(idOf(this), v >>> 0, max(v >>> 0, this.selectionEnd)); },
    get selectionEnd() { return $.selection(idOf(this))[1]; },
    set selectionEnd(v) { $.select(idOf(this), min(this.selectionStart, v >>> 0), v >>> 0); },
    get selectionDirection() { return 'none'; },
    set selectionDirection(v) {},
    setSelectionRange(a, b) { $.select(idOf(this), a >>> 0, b >>> 0); },
    select() { this.focus(); $.select(idOf(this), 0, this.value.length); },
    setRangeText(text, a = this.selectionStart, b = this.selectionEnd) { const v = this.value; this.value = v.slice(0, a) + text + v.slice(b); },
};
class HTMLInputElement extends HTMLElement {
    get type() { const t = lower(this.getAttribute('type') || 'text'); return /^(button|checkbox|color|date|datetime-local|email|file|hidden|image|month|number|password|radio|range|reset|search|submit|tel|text|time|url|week)$/.test(t) ? t : 'text'; }
    set type(v) { this.setAttribute('type', v); }
    get value() { const t = this.type; return (t === 'checkbox' || t === 'radio') && !this.hasAttribute('value') ? 'on' : $.value(idOf(this)); }
    set value(v) { $.setValue(idOf(this), v === null ? '' : str(v)); before.delete(this); }
    get defaultValue() { return this.getAttribute('value') || ''; }
    set defaultValue(v) { this.setAttribute('value', v); }
    get checked() { return $.checked(idOf(this)); }
    set checked(v) { $.setChecked(idOf(this), !!v); }
    get defaultChecked() { return this.hasAttribute('checked'); }
    set defaultChecked(v) { this.toggleAttribute('checked', !!v); }
    get valueAsNumber() { const v = this.value; return v === '' ? NaN : /^(date|month|time)/.test(this.type) ? Date.parse(v) : +v; }
    set valueAsNumber(v) { this.value = v; }
    get valueAsDate() { const d = new Date(this.value); return isNaN(d) ? null : d; }
    get files() { return this.type === 'file' ? filesOf(this) : null; }
    set files(v) { if (this.type === 'file') putFiles(this, v); }
    get indeterminate() { return !!lists.get(this)?.indeterminate; }
    set indeterminate(v) { cached(this, 'mixed', () => 0); lists.get(this).indeterminate = !!v; }
    get list() { const id = this.getAttribute('list'); return id ? document.getElementById(id) : null; }
    get maxLength() { return parseInt(this.getAttribute('maxlength') ?? -1); }
    set maxLength(v) { this.setAttribute('maxlength', v); }
    get size() { return parseInt(this.getAttribute('size')) || 20; }
    set size(v) { this.setAttribute('size', v); }
    stepUp(n = 1) { this.value = (+this.value || 0) + n * (+this.step || 1); }
    stepDown(n = 1) { this.stepUp(-n); }
    showPicker() { if (this.type === 'file' && !$.disabled(idOf(this))) $.activate(idOf(this), false); }
}
hide(HTMLInputElement.prototype, validity);
hide(HTMLInputElement.prototype, selection);
define(HTMLInputElement, 'name placeholder pattern min max step accept autocomplete alt formMethod formTarget formEnctype', 'src formAction', 'disabled readOnly required multiple formNoValidate', 'width height minLength');
kind(HTMLInputElement, 'input');
class HTMLTextAreaElement extends HTMLElement {
    get type() { return 'textarea'; }
    get value() { return $.value(idOf(this)); }
    set value(v) { $.setValue(idOf(this), v === null ? '' : str(v)); before.delete(this); }
    get defaultValue() { return this.textContent; }
    set defaultValue(v) { this.textContent = v; }
    get textLength() { return this.value.length; }
    get rows() { return parseInt(this.getAttribute('rows')) || 2; }
    set rows(v) { this.setAttribute('rows', v); }
    get cols() { return parseInt(this.getAttribute('cols')) || 20; }
    set cols(v) { this.setAttribute('cols', v); }
    get maxLength() { return parseInt(this.getAttribute('maxlength') ?? -1); }
    set maxLength(v) { this.setAttribute('maxlength', v); }
}
hide(HTMLTextAreaElement.prototype, validity);
hide(HTMLTextAreaElement.prototype, selection);
define(HTMLTextAreaElement, 'name placeholder wrap autocomplete', '', 'disabled readOnly required');
kind(HTMLTextAreaElement, 'textarea');
class HTMLButtonElement extends HTMLElement {
    get type() { const t = lower(this.getAttribute('type') || 'submit'); return t === 'button' || t === 'reset' ? t : 'submit'; }
    set type(v) { this.setAttribute('type', v); }
}
hide(HTMLButtonElement.prototype, validity);
define(HTMLButtonElement, 'name value formMethod formTarget formEnctype', 'formAction', 'disabled formNoValidate');
kind(HTMLButtonElement, 'button');
class HTMLSelectElement extends HTMLElement {
    get type() { return this.multiple ? 'select-multiple' : 'select-one'; }
    get options() { return live(this, 'options', HTMLOptionsCollection, () => $.options(idOf(this))); }
    get selectedOptions() { return fixed(wrapAll($.selected(idOf(this))), HTMLCollection); }
    get length() { return this.options.length; }
    set length(v) { this.options.length = v; }
    get selectedIndex() { const s = $.selected(idOf(this)); return s.length ? $.options(idOf(this)).indexOf(s[0]) : -1; }
    set selectedIndex(i) { const o = $.options(idOf(this)); for (const s of $.selected(idOf(this))) $.setChecked(s, false); if (o[i] !== undefined) $.setChecked(o[i], true); }
    get value() { const s = $.selected(idOf(this)); return s.length ? wrap(s[0]).value : ''; }
    set value(v) { this.selectedIndex = [...this.options].findIndex((o) => o.value === str(v)); }
    add(o, before = null) { insert(before && before.parentNode || this, o, typeof before === 'number' ? this.options[before] || null : before); }
    remove(i) { if (i === undefined) remove(this); else if (this.options[i]) remove(this.options[i]); }
    item(i) { return this.options.item(i); }
    namedItem(n) { return this.options.namedItem(n); }
    [Symbol.iterator]() { return this.options[Symbol.iterator](); }
}
hide(HTMLSelectElement.prototype, validity);
define(HTMLSelectElement, 'name autocomplete', '', 'disabled required multiple', 'size');
kind(HTMLSelectElement, 'select');
class HTMLOptionElement extends HTMLElement {
    get value() { return this.getAttribute('value') ?? this.text; }
    set value(v) { this.setAttribute('value', v); }
    get text() { return this.textContent.trim().replace(/\s+/g, ' '); }
    set text(v) { this.textContent = v; }
    get label() { return this.getAttribute('label') ?? this.text; }
    set label(v) { this.setAttribute('label', v); }
    get selected() { const s = this.closest('select'); return s ? $.selected(idOf(s)).includes(idOf(this)) : $.checked(idOf(this)); }
    set selected(v) { $.setChecked(idOf(this), !!v); }
    get defaultSelected() { return this.hasAttribute('selected'); }
    set defaultSelected(v) { this.toggleAttribute('selected', !!v); }
    get index() { const s = this.closest('select'); return s ? $.options(idOf(s)).indexOf(idOf(this)) : 0; }
    get form() { const s = this.closest('select'); return s && s.form; }
}
define(HTMLOptionElement, '', '', 'disabled');
kind(HTMLOptionElement, 'option');
function Option(text, value, selected, on) {
    const o = document.createElement('option');
    if (text !== undefined) o.text = text;
    if (value !== undefined) o.value = value;
    if (selected) o.defaultSelected = true;
    if (on) o.selected = true;
    return o;
}
Option.prototype = HTMLOptionElement.prototype;
class HTMLLabelElement extends HTMLElement { get control() { return wrap($.labelled(idOf(this))); } get form() { const c = this.control; return c && c.form; } }
define(HTMLLabelElement, 'htmlFor:for');
kind(HTMLLabelElement, 'label');
class HTMLOutputElement extends HTMLElement { get value() { return this.textContent; } set value(v) { this.textContent = v; } }
define(HTMLOutputElement, 'name');
kind(HTMLOutputElement, 'output');
class HTMLProgressElement extends HTMLElement { get value() { return +this.getAttribute('value') || 0; } set value(v) { this.setAttribute('value', v); } get max() { return +this.getAttribute('max') || 1; } set max(v) { this.setAttribute('max', v); } get position() { return this.hasAttribute('value') ? this.value / this.max : -1; } }
kind(HTMLProgressElement, 'progress');
class HTMLMeterElement extends HTMLProgressElement { get min() { return +this.getAttribute('min') || 0; } }
kind(HTMLMeterElement, 'meter');
class HTMLFormElement extends HTMLElement {
    get elements() { return live(this, 'elements', HTMLFormControlsCollection, () => $.controls(idOf(this))); }
    get length() { return this.elements.length; }
    get action() { const a = this.getAttribute('action'); return a ? resolve(a) : location.href; }
    set action(v) { this.setAttribute('action', v); }
    get method() { return lower(this.getAttribute('method') || '') === 'post' ? 'post' : 'get'; }
    set method(v) { this.setAttribute('method', v); }
    submit() { $.send(idOf(this), -1); }
    requestSubmit(by) { submit(this, by || null); }
    reset() {
        if (!fire(this, 'reset', cancelable)) return;
        $.reset(idOf(this));
        for (const e of this.elements) if (internals.has(e) && e.formResetCallback) guard(() => e.formResetCallback());
    }
    checkValidity() { const bad = $.invalid(idOf(this), -1); if (bad >= 0) fire(wrap(bad), 'invalid', { cancelable: true }); return bad < 0; }
    reportValidity() { return this.checkValidity(); }
    [Symbol.iterator]() { return this.elements[Symbol.iterator](); }
}
define(HTMLFormElement, 'name target enctype encoding:enctype autocomplete acceptCharset:accept-charset rel', '', 'noValidate');
kind(HTMLFormElement, 'form');
// Pressing things: what the page does first, then what the browser does.

let elsewhere = false, gesture = false;
function press(e, event) {
    const target = $.target(idOf(e));
    const active = wrap(target);
    let undo = null;
    if (active && !$.disabled(target) && active instanceof HTMLInputElement && (active.type === 'checkbox' || active.type === 'radio')) {
        const old = active.type === 'radio' ? $.group(target).find((r) => $.checked(r)) ?? -1 : target, was = $.checked(target);
        if (active.type === 'checkbox' || !was) {
            $.setChecked(target, !was);
            undo = () => { if (active.type === 'checkbox') $.setChecked(target, was); else if (old >= 0) $.setChecked(old, true); else $.setChecked(target, false); };
        } else undo = () => {};
        undo.changed = $.checked(target) !== was;
    }
    if (!send(event, e)) {
        if (undo) undo();
        return false;
    }
    if (e instanceof HTMLMediaElement && event.type === 'click' && event.isTrusted && e.controls && (!active || !active.href)) { filmClicked(e, event.clientX, event.clientY); return true; }
    if (!active || $.disabled(target)) return true;
    if (event.type !== 'click') {
        if (active.localName === 'a' || active.localName === 'area') $.activate(target, true);
        return true;
    }
    if (undo) {
        if (undo.changed && active.isConnected) fire(active, 'input', { bubbles: true, composed: true }), fire(active, 'change', bubbling);
        return true;
    }
    if (active instanceof HTMLLabelElement) {
        const control = active.control;
        if (control && !control.contains(e)) {
            if ($.focusable(idOf(control)) && event.isTrusted) $.setFocus(idOf(control)), refocus();
            if (!/^(text|password|email|search|url|tel|number|date|textarea|select-one|select-multiple)/.test(control.type || '')) control.click();
        }
    } else if (active instanceof HTMLButtonElement || active instanceof HTMLInputElement) {
        if (active.type === 'file') { $.activate(target, false); return true; }
        const form = active.form;
        const popup = active.getAttribute('popovertarget') && document.getElementById(active.getAttribute('popovertarget'));
        if (popup && popup.popover !== null && (!form || active.type === 'button')) {
            const how = lower(active.getAttribute('popovertargetaction') || '');
            popup.togglePopover(how === 'show' ? true : how === 'hide' ? false : undefined);
            return true;
        }
        if (!form) return true;
        if (active.type === 'reset') form.reset();
        else if (active.type === 'submit' || active.type === 'image') submit(form, active);
    } else if (active instanceof HTMLOptionElement) {
        $.activate(target, false);
        const s = active.closest('select');
        if (s) fire(s, 'input', bubbling), fire(s, 'change', bubbling);
    } else if (active.localName === 'summary') {
        $.activate(target, false);
        later(() => { if (active.parentNode) fire(active.parentNode, 'toggle'); });
    } else {
        const href = active.getAttribute && active.getAttribute('href');
        if (href && /^\s*javascript:/i.test(href)) {
            let code = href.replace(/^\s*javascript:/i, '');
            try { code = decodeURIComponent(code); } catch {}
            later(() => (0, eval)(code));
        } else $.activate(target, elsewhere);
    }
    return true;
}
function submit(form, by) {
    const id = by ? idOf(by) : -1;
    const bad = $.invalid(idOf(form), id);
    if (bad >= 0) {
        if (fire(wrap(bad), 'invalid', { cancelable: true })) $.refuse(bad), refocus();
        return;
    }
    if (fire(form, 'submit', { ...cancelable, submitter: by }, SubmitEvent)) $.send(idOf(form), id);
}

// The focus

let focused = null;
/// What was in a field when the focus came to it, to tell whether that was changed.
const before = new Map();
function commit(e) {
    if (e && before.has(e) && before.get(e) !== e.value) before.set(e, e.value), fire(e, 'change', bubbling);
}
function refocus() {
    const now = wrap($.focus());
    if (now === focused) return;
    const old = focused;
    focused = now;
    if (old && old.isConnected) {
        commit(old);
        before.delete(old);
        fire(old, 'blur', { relatedTarget: now, composed: true }, FocusEvent);
        fire(old, 'focusout', { bubbles: true, relatedTarget: now, composed: true }, FocusEvent);
    }
    if (now && focused === now) {
        if (now instanceof HTMLTextAreaElement || now instanceof HTMLInputElement && !/^(checkbox|radio|button|submit|reset|image|file)$/.test(now.type)) before.set(now, now.value);
        fire(now, 'focus', { relatedTarget: old, composed: true }, FocusEvent);
        fire(now, 'focusin', { bubbles: true, relatedTarget: old, composed: true }, FocusEvent);
    }
}

// The document

class Document extends Node {
    get nodeName() { return '#document'; }
    get ownerDocument() { return null; }
    get textContent() { return null; }
    set textContent(v) {}
    get documentElement() { return wrap($.elementChild(idOf(this), 1)); }
    get head() { return child(this, 'head'); }
    get body() { return child(this, 'body'); }
    set body(v) { const b = this.body; if (b) this.documentElement.replaceChild(v, b); else this.documentElement.appendChild(v); }
    get doctype() { return wrap($.children(idOf(this)).find((c) => $.type(c) === 10) ?? -1); }
    get title() { const t = this.querySelector('title'); return t ? t.textContent.trim().replace(/\s+/g, ' ') : ''; }
    set title(v) {
        let t = this.querySelector('title');
        if (!t && this.head) t = insert(this.head, this.createElement('title'), null);
        if (t) t.textContent = v;
    }
    get URL() { return this === document ? $.address() : 'about:blank'; }
    get documentURI() { return this.URL; }
    get location() { return this === document ? location : null; }
    set location(v) { location.href = v; }
    get domain() { return location.hostname; }
    set domain(v) {}
    get referrer() { return $.referrer(); }
    get cookie() { return $.cookies(); }
    set cookie(v) { $.setCookie(str(v)); }
    get readyState() { return this === document ? ready : 'complete'; }
    get compatMode() { return 'CSS1Compat'; }
    get characterSet() { return 'UTF-8'; }
    get charset() { return 'UTF-8'; }
    get inputEncoding() { return 'UTF-8'; }
    get contentType() { return 'text/html'; }
    get lastModified() { return new Date().toLocaleString(); }
    get dir() { return this.documentElement.dir; }
    set dir(v) { this.documentElement.dir = v; }
    get designMode() { return 'off'; }
    get hidden() { return false; }
    get visibilityState() { return 'visible'; }
    get defaultView() { return this === document ? G : null; }
    get activeElement() { return seenFrom(wrap($.focus()), this) || this.body; }
    get currentScript() { return wrap($.current()); }
    get scrollingElement() { return this.documentElement; }
    get fullscreenElement() { return null; }
    get fullscreenEnabled() { return false; }
    get pointerLockElement() { return null; }
    get timeline() { return timeline; }
    getAnimations() { return goingOn(this, true); }
    get implementation() { return implementation; }
    get fonts() { return fonts; }
    get styleSheets() { return sheetsIn(this); }
    get adoptedStyleSheets() { return adoptedOf(this); }
    set adoptedStyleSheets(v) { adopt(this, v); }
    get forms() { return live(this, 'forms', HTMLCollection, () => $.byTag(idOf(this), 'form')); }
    get images() { return live(this, 'images', HTMLCollection, () => $.byTag(idOf(this), 'img')); }
    get scripts() { return live(this, 'scripts', HTMLCollection, () => $.byTag(idOf(this), 'script')); }
    get links() { return live(this, 'links', HTMLCollection, () => $.query(idOf(this), 'a[href], area[href]', true)); }
    get anchors() { return live(this, 'anchors', HTMLCollection, () => $.query(idOf(this), 'a[name]', true)); }
    get embeds() { return live(this, 'embeds', HTMLCollection, () => $.byTag(idOf(this), 'embed')); }
    get all() { return live(this, 'all', HTMLCollection, () => $.byTag(idOf(this), '*')); }
    getElementById(id) { return wrap($.byId(idOf(this), str(id))); }
    getElementsByName(name) { name = str(name); return live(this, 'name ' + name, NodeList, () => $.byTag(idOf(this), '*').filter((e) => $.attr(e, 'name') === name)); }
    createElement(name, o) {
        name = lower(name);
        if (!/^[a-z:_][^\s\/>\0]*$/i.test(name)) fail('InvalidCharacterError', `Failed to execute 'createElement' on 'Document': The tag name provided ('${name}') is not a valid name.`);
        const C = registry.get(name);
        if (C) return new C();
        return wrap($.create(name));
    }
    createElementNS(ns, name) {
        name = str(name).replace(/^.*:/, '');
        const id = $.create(lower(name));
        if (ns && ns !== 'http://www.w3.org/1999/xhtml') $.setForeign(id);
        return wrap(id);
    }
    createTextNode(s) { return wrap($.createText(str(s))); }
    createCDATASection(s) { return this.createTextNode(s); }
    createComment(s) { return wrap($.createComment(str(s))); }
    createDocumentFragment() { return wrap($.fragment()); }
    createAttribute(name) { return new Attr(null, lower(name), ''); }
    createAttributeNS(ns, name) { return new Attr(null, str(name), ''); }
    createEvent(name) {
        const C = { event: Event, events: Event, htmlevents: Event, customevent: CustomEvent, mouseevent: MouseEvent, mouseevents: MouseEvent, uievent: UIEvent, uievents: UIEvent, keyboardevent: KeyboardEvent, messageevent: MessageEvent }[lower(name)];
        if (!C) fail('NotSupportedError', `The provided event type ('${name}') is invalid.`);
        return new C('');
    }
    createRange() { return new Range(); }
    createTreeWalker(root, show, filter) { return new TreeWalker(root, show, filter); }
    createNodeIterator(root, show, filter) { return new NodeIterator(root, show, filter); }
    importNode(n, deep) { return awaken(n.cloneNode(deep)); }
    adoptNode(n) { remove(n); return n; }
    elementFromPoint(x, y) { return seenFrom(wrap($.hit(+x, +y)), this); }
    elementsFromPoint(x, y) { return allAt(this, x, y); }
    getSelection() { return selected; }
    hasFocus() { return true; }
    execCommand(what) { if (lower(what) === 'copy' && gesture) { $.copyText($.selectedText()); return true; } return false; }
    queryCommandSupported(what) { return lower(what) === 'copy'; }
    queryCommandEnabled(what) { return lower(what) === 'copy'; }
    write(...text) { $.write(text.map(str).join('')); }
    writeln(...text) { $.write(text.map(str).join('') + '\n'); }
    open() { return this; }
    close() {}
    exitFullscreen() { return Promise.resolve(); }
    evaluate() { fail('NotSupportedError', 'XPath is not supported.'); }
    hasStorageAccess() { return Promise.resolve(true); }
}
const child = (doc, name) => { const html = $.elementChild(idOf(doc), 1); return html < 0 ? null : wrap($.elements(html).find((c) => $.name(c) === name) ?? -1); };
hide(Document.prototype, parentNode);
hide(Document.prototype, byTag);
onEvents(Document.prototype, everywhere + ' readystatechange visibilitychange DOMContentLoaded fullscreenchange fullscreenerror copy cut paste');
class HTMLDocument extends Document {}
class StyleSheetList { get length() { return itemsOf(this).length; } item(i) { return itemsOf(this)[i] || null; } [Symbol.iterator]() { return itemsOf(this).values(); } }
let ready = 'loading';
const document = create(0, HTMLDocument);
const newDocument = (html) => wrap($.newDocument(html));
const implementation = {
    createHTMLDocument(title = '') { const d = newDocument(''); d.title = title; return d; },
    createDocument() { return newDocument(''); },
    createDocumentType(name) { return { name }; },
    hasFeature() { return true; },
};
class DOMParser {
    parseFromString(text, type) { return newDocument(str(text)); }
}
class XMLSerializer { serializeToString(n) { return $.outer(idOf(n)); } }

// Going through the tree

const NodeFilter = { FILTER_ACCEPT: 1, FILTER_REJECT: 2, FILTER_SKIP: 3, SHOW_ALL: 0xffffffff, SHOW_ELEMENT: 1, SHOW_ATTRIBUTE: 2, SHOW_TEXT: 4, SHOW_COMMENT: 128, SHOW_DOCUMENT: 256, SHOW_DOCUMENT_FRAGMENT: 1024 };
class TreeWalker {
    #filter;
    constructor(root, show = NodeFilter.SHOW_ALL, filter = null) {
        this.root = root;
        this.whatToShow = show === null ? NodeFilter.SHOW_ALL : show >>> 0;
        this.filter = filter;
        this.currentNode = root;
    }
    accepts(n) {
        if (!(this.whatToShow >>> (n.nodeType - 1) & 1)) return 3;
        const f = this.filter;
        return f ? +(typeof f === 'function' ? f(n) : f.acceptNode(n)) : 1;
    }
    nextNode() {
        let n = this.currentNode, r = 1;
        while (true) {
            let next = r !== 2 && n.firstChild;
            while (!next) {
                if (n === this.root || !n) return null;
                next = n.nextSibling;
                if (!next) n = n.parentNode;
            }
            n = next;
            r = this.accepts(n);
            if (r === 1) return this.currentNode = n;
        }
    }
    previousNode() {
        let n = this.currentNode;
        while (n !== this.root) {
            let p = n.previousSibling;
            if (p) { while (p.lastChild && this.accepts(p) !== 2) p = p.lastChild; } else p = n.parentNode;
            if (!p) return null;
            n = p;
            if (this.accepts(n) === 1) return this.currentNode = n;
        }
        return null;
    }
    parentNode() { for (let n = this.currentNode; n && n !== this.root; ) { n = n.parentNode; if (n && this.accepts(n) === 1) return this.currentNode = n; } return null; }
    #step(first, next) { for (let n = this.currentNode[first]; n; n = n[next]) if (this.accepts(n) === 1) return this.currentNode = n; return null; }
    firstChild() { return this.#step('firstChild', 'nextSibling'); }
    lastChild() { return this.#step('lastChild', 'previousSibling'); }
    nextSibling() { return this.currentNode === this.root ? null : this.#step('nextSibling', 'nextSibling'); }
    previousSibling() { return this.currentNode === this.root ? null : this.#step('previousSibling', 'previousSibling'); }
}
class NodeIterator {
    #w; #first = true;
    constructor(root, show, filter) { this.#w = new TreeWalker(root, show, filter); this.root = root; }
    nextNode() { if (this.#first) { this.#first = false; if (this.#w.accepts(this.root) === 1) return this.root; } return this.#w.nextNode(); }
    previousNode() { return this.#w.previousNode(); }
    detach() {}
}
class Range {
    startContainer = document; startOffset = 0; endContainer = document; endOffset = 0;
    get collapsed() { return this.startContainer === this.endContainer && this.startOffset === this.endOffset; }
    get commonAncestorContainer() { let n = this.startContainer; while (n && !n.contains(this.endContainer)) n = n.parentNode; return n; }
    setStart(n, o) { this.startContainer = n; this.startOffset = o; if (this.endContainer === document) this.collapse(true); }
    setEnd(n, o) { this.endContainer = n; this.endOffset = o; }
    #index(n) { return [...n.parentNode.childNodes].indexOf(n); }
    setStartBefore(n) { this.setStart(n.parentNode, this.#index(n)); }
    setStartAfter(n) { this.setStart(n.parentNode, this.#index(n) + 1); }
    setEndBefore(n) { this.setEnd(n.parentNode, this.#index(n)); }
    setEndAfter(n) { this.setEnd(n.parentNode, this.#index(n) + 1); }
    selectNode(n) { this.setStartBefore(n); this.setEndAfter(n); }
    selectNodeContents(n) { this.setStart(n, 0); this.setEnd(n, n.nodeType === 3 ? n.length : n.childNodes.length); }
    collapse(start) { if (start) this.endContainer = this.startContainer, this.endOffset = this.startOffset; else this.startContainer = this.endContainer, this.startOffset = this.endOffset; }
    cloneRange() { return assign(new Range(), this); }
    detach() {}
    createContextualFragment(html) { const f = document.createDocumentFragment(); for (const id of $.parse(str(html), 'body', true)) f.appendChild(wrap(id)); return awaken(f); }
    insertNode(n) {
        const at = this.startContainer;
        if (at.nodeType === 3) { const rest = at.splitText(this.startOffset); insert(at.parentNode, n, rest); } else insert(at, n, at.childNodes[this.startOffset] || null);
    }
    deleteContents() {
        const { startContainer: a, startOffset: i, endContainer: b, endOffset: j } = this;
        if (a === b) { if (a.nodeType === 3) a.deleteData(i, j - i); else for (const n of [...a.childNodes].slice(i, j)) remove(n); }
        this.collapse(true);
    }
    #box() { const n = this.startContainer; return n.nodeType === 1 ? n : n.parentElement || document.body; }
    getBoundingClientRect() { return rectOf(this.#box()); }
    getClientRects() { return [this.getBoundingClientRect()]; }
    toString() { const { startContainer: a, endContainer: b } = this; return a === b ? a.nodeType === 3 ? a.data.slice(this.startOffset, this.endOffset) : a.textContent : ''; }
}
class Selection {
    #range = null;
    get rangeCount() { return this.#range ? 1 : 0; }
    get isCollapsed() { return this.toString() === ''; }
    get type() { return this.isCollapsed ? 'None' : 'Range'; }
    get anchorNode() { return this.#range && this.#range.startContainer; }
    get anchorOffset() { return this.#range ? this.#range.startOffset : 0; }
    get focusNode() { return this.#range && this.#range.endContainer; }
    get focusOffset() { return this.#range ? this.#range.endOffset : 0; }
    getRangeAt() { if (!this.#range) fail('IndexSizeError', '0 is not a valid index.'); return this.#range; }
    addRange(r) { this.#range = r; const n = r.startContainer; $.selectNode(idOf(n)); }
    removeAllRanges() { this.#range = null; $.selectNode(-1); }
    removeRange() { this.removeAllRanges(); }
    empty() { this.removeAllRanges(); }
    selectAllChildren(n) { const r = new Range(); r.selectNodeContents(n); this.addRange(r); }
    collapse(n, o = 0) { if (!n) return this.removeAllRanges(); const r = new Range(); r.setStart(n, o); r.collapse(true); this.#range = r; }
    setBaseAndExtent(a, i, b, j) { const r = new Range(); r.setStart(a, i); r.setEnd(b, j); this.addRange(r); }
    containsNode() { return false; }
    toString() { return $.selectedText(); }
}
const selected = new Selection();

// Being told about changes

class MutationRecord {}
class MutationObserver {
    #f; #targets = []; #records = []; #waiting = false;
    constructor(f) { if (typeof f !== 'function') throw new TypeError("Failed to construct 'MutationObserver': parameter 1 is not of type 'Function'."); this.#f = f; }
    observe(target, o) {
        if (!(target instanceof Node)) throw new TypeError("Failed to execute 'observe' on 'MutationObserver': parameter 1 is not of type 'Node'.");
        o = { ...o };
        if (o.attributes === undefined && (o.attributeOldValue || o.attributeFilter)) o.attributes = true;
        if (o.characterData === undefined && o.characterDataOldValue) o.characterData = true;
        this.#targets = this.#targets.filter((t) => t.target !== target);
        this.#targets.push({ target, o });
        if (!observers.includes(this)) observers.push(this);
    }
    disconnect() { this.#targets = []; this.#records = []; const i = observers.indexOf(this); if (i >= 0) observers.splice(i, 1); }
    takeRecords() { const r = this.#records; this.#records = []; return r; }
    note(target, type, make) {
        const wanted = this.#targets.filter(({ target: t, o }) => o[type] && (t === target || o.subtree && t.contains(target)));
        if (wanted.length === 0) return;
        const parts = make();
        if (type === 'attributes' && !wanted.some(({ o }) => !o.attributeFilter || o.attributeFilter.includes(parts.attributeName))) return;
        const r = assign(new MutationRecord(), { type, target, addedNodes: fixed([]), removedNodes: fixed([]), previousSibling: null, nextSibling: null, attributeName: null, attributeNamespace: null, oldValue: null }, parts);
        if (isArray(r.addedNodes)) r.addedNodes = fixed(r.addedNodes), r.removedNodes = fixed(r.removedNodes);
        if (!wanted.some(({ o }) => type === 'attributes' ? o.attributeOldValue : o.characterDataOldValue)) r.oldValue = null;
        this.#records.push(r);
        if (!this.#waiting) {
            this.#waiting = true;
            queueMicrotask(() => {
                this.#waiting = false;
                const all = this.takeRecords();
                if (all.length) guard(() => this.#f.call(this, all, this));
            });
        }
    }
}
const noteOf = MutationObserver.prototype.note;
hide(MutationObserver.prototype, { note: noteOf });

const watchers = new Set();
/// When they may look the next time, and how the page looked the last time.
let lookAt = 0, looked = -1;
const watch = (w) => { watchers.add(w); looked = -1; $.wake(max(0, lookAt - now())); };
/// Looking means working out the whole layout. A page that is still being put together changes
/// all the time, so most of the time is kept for getting on with that.
function lookAll() {
    const from = now();
    looked = $.looks(true);
    for (const w of [...watchers]) w.look();
    lookAt = now() + min(max(16, 4 * (now() - from)), 250);
}
const mustLook = () => watchers.size > 0 && $.looks(false) !== looked;
class IntersectionObserver {
    #f; #targets = new Map(); #margin; #thresholds;
    constructor(f, o) {
        o = Object(o);
        this.#f = f;
        this.root = o.root || null;
        this.rootMargin = o.rootMargin || '0px 0px 0px 0px';
        this.#margin = this.rootMargin.split(/\s+/).map((v) => [parseFloat(v) || 0, v.endsWith('%')]);
        this.#thresholds = [].concat(o.threshold === undefined ? 0 : o.threshold);
        this.thresholds = this.#thresholds;
    }
    observe(e) { this.#targets.set(e, -1); watch(this); }
    unobserve(e) { this.#targets.delete(e); if (!this.#targets.size) watchers.delete(this); }
    disconnect() { this.#targets.clear(); watchers.delete(this); }
    takeRecords() { return []; }
    look() {
        const m = this.#margin, view = this.root instanceof Element ? rectOf(this.root) : new DOMRect(0, 0, G.innerWidth, G.innerHeight);
        const side = (i, size) => { const [v, percent] = m[i] || m[i - 2] || m[0]; return percent ? v * size / 100 : v; };
        const top = view.top - side(0, view.height), right = view.right + side(1, view.width), bottom = view.bottom + side(2, view.height), left = view.left - side(3, view.width);
        const entries = [];
        for (const [e, old] of this.#targets) {
            const r = e.isConnected ? $.rect(idOf(e)) : null, box = r ? new DOMRect(r[0], r[1], r[2], r[3]) : new DOMRect();
            const w = min(right, box.right) - max(left, box.left), h = min(bottom, box.bottom) - max(top, box.top);
            const isIntersecting = r !== null && w >= 0 && h >= 0, area = box.width * box.height;
            const ratio = !isIntersecting ? 0 : area > 0 ? w * h / area : 1;
            const step = isIntersecting ? 1 + this.#thresholds.filter((t) => ratio >= t).length : 0;
            if (step === old) continue;
            this.#targets.set(e, step);
            const seen = isIntersecting ? new DOMRect(max(left, box.left), max(top, box.top), w, h) : new DOMRect();
            entries.push(assign(new IntersectionObserverEntry(), { target: e, isIntersecting: isIntersecting && ratio >= min(...this.#thresholds), intersectionRatio: ratio, boundingClientRect: box, intersectionRect: seen, rootBounds: new DOMRect(left, top, right - left, bottom - top), time: now() }));
        }
        if (entries.length) guard(() => this.#f.call(this, entries, this));
    }
}
class IntersectionObserverEntry {}
for (const k of ['isIntersecting', 'intersectionRatio', 'boundingClientRect', 'intersectionRect', 'target', 'time']) IntersectionObserverEntry.prototype[k] = undefined;
class ResizeObserverEntry {}
class ResizeObserver {
    #f; #targets = new Map();
    constructor(f) { this.#f = f; }
    observe(e) { this.#targets.set(e, null); watch(this); }
    unobserve(e) { this.#targets.delete(e); if (!this.#targets.size) watchers.delete(this); }
    disconnect() { this.#targets.clear(); watchers.delete(this); }
    look() {
        const entries = [];
        for (const [e, old] of this.#targets) {
            const [bl, bt, cw, ch] = $.box(idOf(e)), r = rectOf(e);
            const pad = (a) => parseFloat(computed(e, 'padding-' + a)) || 0;
            const width = max(cw - pad('left') - pad('right'), 0), height = max(ch - pad('top') - pad('bottom'), 0);
            if (old && old[0] === width && old[1] === height) continue;
            this.#targets.set(e, [width, height]);
            entries.push(assign(new ResizeObserverEntry(), { target: e, contentRect: new DOMRect(pad('left'), pad('top'), width, height), borderBoxSize: [{ inlineSize: r.width, blockSize: r.height }], contentBoxSize: [{ inlineSize: width, blockSize: height }], devicePixelContentBoxSize: [{ inlineSize: width * G.devicePixelRatio, blockSize: height * G.devicePixelRatio }] }));
        }
        if (entries.length) guard(() => this.#f.call(this, entries, this));
    }
}
class PerformanceObserver { observe() {} disconnect() {} takeRecords() { return []; } }
hide(PerformanceObserver, { supportedEntryTypes: [] });

// Elements that pages define

const registry = new Map(), names = new Map(), upgraded = new WeakMap(), promised = new Map();
let upgrading = null;
/// Those that have begun to come to life. One whose constructor failed never gets further.
const begun = new WeakSet();
function upgrade(e) {
    const C = registry.get(e.localName);
    if (!C || begun.has(e) || upgraded.has(e)) return;
    begun.add(e);
    // What it is told afterwards is how things are now, whatever the constructor changes.
    const seen = C.observedAttributes ? [...C.observedAttributes].map(str) : [];
    const first = seen.map((n) => [n, $.attr(idOf(e), n)]).filter((a) => a[1] !== null), here = e.isConnected;
    setPrototypeOf(e, C.prototype);
    upgrading = e;
    let made = false;
    guard(() => { new C(); made = true; });
    upgrading = null;
    if (!made) return;
    upgraded.set(e, seen);
    const all = first.map(([n, v]) => () => { if (e.attributeChangedCallback) guard(() => e.attributeChangedCallback(n, null, v, null)); });
    if (here) all.push(came(e));
    // They come before what has happened to it since.
    const list = news.get(e);
    if (list) list.unshift(...all); else for (const f of all) f();
}
const internals = new WeakMap();
/// The states of a custom element, for `:state()`.
class CustomStateSet extends Set {
    #told = () => {};
    static watch(s, f) { s.#told = f; }
    add(v) { super.add(str(v)); this.#told(); return this; }
    delete(v) { const had = super.delete(v); this.#told(); return had; }
    clear() { super.clear(); this.#told(); }
}
const watchStates = CustomStateSet.watch;
delete CustomStateSet.watch;
const flagNames = ['valueMissing', 'typeMismatch', 'patternMismatch', 'tooLong', 'tooShort', 'rangeUnderflow', 'rangeOverflow', 'stepMismatch', 'badInput', 'customError'];
class ElementInternals {
    #element; #entries = []; #flags = {}; #message = ''; #states = new CustomStateSet(); #field;
    constructor(e) {
        if (!(e instanceof HTMLElement)) throw new TypeError('Illegal constructor');
        this.#element = e;
        this.#field = !!Object(e.constructor).formAssociated;
        watchStates(this.#states, () => this.#tell());
        if (this.#field) this.#tell();
    }
    #tell() {
        const clean = (s) => str(s).replaceAll('\0', '');
        $.internals(idOf(this.#element), this.#field, this.#entries.map(([k, v]) => (k === null ? '' : '=' + clean(k)) + '\0' + clean(v) + '\0').join(''), this.#message !== '', [...this.#states].map((s) => clean(s) + '\0').join(''));
    }
    #needsField() { if (!this.#field) fail('NotSupportedError', 'The target element is not a form-associated custom element.'); }
    get shadowRoot() { return wrap($.shadow(idOf(this.#element))); }
    get states() { return this.#states; }
    get form() { this.#needsField(); return wrap($.formOf(idOf(this.#element))); }
    get labels() { this.#needsField(); return fixed(wrapAll($.labels(idOf(this.#element)))); }
    get willValidate() { this.#needsField(); return !this.#element.hasAttribute('disabled'); }
    get validationMessage() { this.#needsField(); return this.#message; }
    get validity() { this.#needsField(); const v = new ValidityState(); for (const n of flagNames) v[n] = !!this.#flags[n]; v.valid = this.#message === ''; return v; }
    setFormValue(v) {
        this.#needsField();
        this.#entries = v === null || v === undefined ? [] : v instanceof FormData ? fieldsOf(v).filter((p) => typeof p[1] === 'string') : v instanceof Blob ? [] : [[null, v]];
        this.#tell();
    }
    setValidity(flags, message) {
        this.#needsField();
        const bad = flagNames.some((n) => Object(flags)[n]);
        if (bad && !message) throw new TypeError("Failed to execute 'setValidity' on 'ElementInternals': The second argument should not be empty if one or more flags in the first argument are true.");
        this.#flags = bad ? { ...flags } : {};
        this.#message = bad ? str(message) : '';
        this.#tell();
    }
    checkValidity() { const ok = this.validity.valid || !this.willValidate; if (!ok) fire(this.#element, 'invalid', cancelable); return ok; }
    reportValidity() { return this.checkValidity(); }
}
class CustomElementRegistry {
    define(name, C) {
        name = str(name);
        if (!/^[a-z][^A-Z]*-[^A-Z]*$/.test(name)) fail('SyntaxError', `"${name}" is not a valid custom element name`);
        if (registry.has(name) || names.has(C)) fail('NotSupportedError', `the name "${name}" has already been used with this registry`);
        registry.set(name, C);
        names.set(C, name);
        $.define(name);
        const due = [];
        for (const id of $.custom(0)) {
            if ($.name(id) !== name) continue;
            const e = wrap(id);
            tellLater(due, e, () => upgrade(e));
        }
        deliver(due);
        const p = promised.get(name);
        if (p) p.resolve(C), promised.delete(name);
    }
    get(name) { return registry.get(name); }
    getName(C) { return names.get(C) ?? null; }
    upgrade(n) { awaken(n); }
    whenDefined(name) {
        if (registry.has(name)) return Promise.resolve(registry.get(name));
        if (!promised.has(name)) promised.set(name, Promise.withResolvers());
        return promised.get(name).promise;
    }
}
const customElements = new CustomElementRegistry();

// Style sheets

class CSSRule { constructor(cssText) { this.cssText = cssText; const brace = cssText.indexOf('{'); this.selectorText = cssText.slice(0, brace).trim(); this.type = this.selectorText.startsWith('@media') ? 4 : this.selectorText.startsWith('@') ? 0 : 1; } get style() { const { cssText } = this; return styleProxy(new CSSStyleDeclaration(() => cssText.slice(cssText.indexOf('{') + 1, cssText.lastIndexOf('}')), () => {})); } }
class CSSStyleRule extends CSSRule {}
class CSSRuleList { get length() { return itemsOf(this).length; } item(i) { return itemsOf(this)[i] || null; } [Symbol.iterator]() { return itemsOf(this).values(); } }
function splitRules(text) {
    const out = [];
    let depth = 0, from = 0, quote = '';
    for (let i = 0; i < text.length; i++) {
        const c = text[i];
        if (quote) { if (c === '\\') i++; else if (c === quote) quote = ''; } else if (c === '"' || c === "'") quote = c;
        else if (c === '/' && text[i + 1] === '*') { const end = text.indexOf('*/', i + 2); i = end < 0 ? text.length : end + 1; }
        else if (c === '{') depth++;
        else if (c === '}' && --depth <= 0 || c === ';' && depth === 0) { depth = 0; const r = text.slice(from, i + 1).trim(); if (r) out.push(r); from = i + 1; }
    }
    return out;
}
let made = 0;
class CSSStyleSheet {
    #owner; #rules = null; #list; #number = 0;
    constructor(owner) { this.#owner = owner instanceof Node ? owner : null; this.#list = proxyOf(CSSRuleList, () => this.#all()); }
    get ownerNode() { return this.#owner; }
    get href() { return this.#owner instanceof HTMLLinkElement ? this.#owner.href : null; }
    get type() { return 'text/css'; }
    get media() { return { mediaText: this.#owner ? this.#owner.media : '', length: 0 }; }
    get disabled() { return false; }
    set disabled(v) { if (this.#owner) $.sheetText(idOf(this.#owner), v ? '' : this.#text()); }
    get title() { return ''; }
    #all() {
        if (!this.#rules) this.#rules = splitRules(this.#owner ? $.sheetSource(idOf(this.#owner)) : '').map((t) => new CSSStyleRule(t));
        return this.#rules;
    }
    #text() { return this.#all().map((r) => r.cssText).join('\n'); }
    #write(added) {
        if (this.#owner) { if (added) $.sheetMore(idOf(this.#owner), added); else $.sheetText(idOf(this.#owner), this.#text()); }
        else if (this.#number) { if (added) $.madeMore(this.#number, added); else $.madeText(this.#number, this.#text()); }
    }
    /// The number that it is known by once it is used.
    static number(s) {
        if (!s.#number) s.#number = ++made, $.madeText(made, s.#text());
        return s.#number;
    }
    get cssRules() { return this.#list; }
    get rules() { return this.#list; }
    insertRule(rule, at = 0) {
        const all = this.#all();
        if (at > all.length) fail('IndexSizeError', 'The index is larger than the number of rules.');
        const r = new CSSStyleRule(str(rule));
        const last = at === all.length;
        all.splice(at, 0, r);
        this.#write(last ? r.cssText : null);
        return at;
    }
    addRule(selector, style, at = this.#all().length) { this.insertRule(`${selector} { ${style} }`, at); return -1; }
    deleteRule(i) { this.#all().splice(i, 1); this.#write(null); }
    removeRule(i) { this.deleteRule(i); }
    replaceSync(text) { this.#rules = splitRules(str(text)).map((t) => new CSSStyleRule(t)); this.#write(null); }
    replace(text) { this.replaceSync(text); return Promise.resolve(this); }
}
const sheetNumber = CSSStyleSheet.number;
delete CSSStyleSheet.number;
/// The list of a document or a shadow root, which can also be changed in place.
const adopted = new WeakMap();
function adoptedOf(root) {
    let known = adopted.get(root);
    if (!known) {
        const list = [], use = () => $.adopt(idOf(root), list.filter((s) => s instanceof CSSStyleSheet).map(sheetNumber).join());
        const proxy = new Proxy(list, {
            __proto__: null,
            set(t, k, v) { t[k] = v; use(); return true; },
            deleteProperty(t, k) { delete t[k]; use(); return true; },
        });
        adopted.set(root, known = { list, use, proxy });
    }
    return known.proxy;
}
function adopt(root, sheets) {
    sheets = [...sheets];
    if (sheets.some((s) => !(s instanceof CSSStyleSheet))) throw new TypeError("Failed to set the 'adoptedStyleSheets' property: Failed to convert value to 'CSSStyleSheet'.");
    if (sheets.some((s) => s.ownerNode)) fail('NotAllowedError', "Can't adopt non-constructed stylesheets.");
    adoptedOf(root);
    const { list, use } = adopted.get(root);
    list.length = 0;
    list.push(...sheets);
    use();
}
const CSS = {
    supports(a, b) { return b === undefined ? $.supportsText(str(a)) : isKnown(kebab(str(a))) ? $.supports(kebab(str(a)), str(b)) : str(a).startsWith('--'); },
    escape(s) { return str(s).replace(/[\0-\x1f\x7f]|^-?\d/g, (c) => c.length > 1 ? '-\\3' + c[1] + ' ' : '\\' + c.charCodeAt(0).toString(16) + ' ').replace(/[^\w\u0080-\uffff\\ -]/g, '\\$&').replace(/^-$/, '\\-'); },
};
function computed(e, name, pseudo) { return $.computed(idOf(e), pseudo || '', name); }
function getComputedStyle(e, pseudo) {
    if (!(e instanceof Element)) throw new TypeError("Failed to execute 'getComputedStyle' on 'Window': parameter 1 is not of type 'Element'.");
    pseudo = /^:?:(before|after)$/.exec(pseudo || '')?.[1] || '';
    const get = (n) => computed(e, n, pseudo);
    const base = Object.create(CSSStyleDeclaration.prototype, {
        getPropertyValue: { value: (n) => get(kebabName(n)) }, getPropertyPriority: { value: () => '' }, setProperty: { value() { fail('NoModificationAllowedError', 'These styles are computed.'); } },
        length: { value: 0 }, cssText: { value: '' }, item: { value: () => '' },
    });
    return new Proxy(base, { __proto__: null, get: (t, k) => typeof k === 'symbol' || k in t ? t[k] : get(kebab(k)), has: (t, k) => k in t || typeof k === 'string' && isProperty(kebab(k)) });
}

// Time

let count = 0, frames = [], idle = [], lastFrame = 0;
const timers = new Map();
let depth = 0;
function start(f, ms, args, every) {
    if (typeof f !== 'function') { const code = str(f); f = () => (0, eval)(code); }
    ms = max(+ms || 0, depth > 5 ? 4 : 0);
    const id = ++count;
    timers.set(id, { f, args, at: now() + ms, every: every ? max(ms, 4) : -1, depth: depth + 1 });
    $.wake(ms);
    return id;
}
const later = (f) => { start(f, 0, [], false); };
const setTimeout = (f, ms, ...args) => start(f, ms, args, false);
const setInterval = (f, ms, ...args) => start(f, ms, args, true);
const clearTimeout = (id) => { timers.delete(id); };
const requestAnimationFrame = (f) => { const id = ++count; frames.push([id, f]); $.wake(max(0, lastFrame + 16 - now())); return id; };
const cancelAnimationFrame = (id) => { frames = frames.filter((f) => f[0] !== id); };
const requestIdleCallback = (f) => { const id = ++count; idle.push([id, f]); $.wake(1); return id; };
const cancelIdleCallback = (id) => { idle = idle.filter((f) => f[0] !== id); };
const queueMicrotask = (f) => { if (typeof f !== 'function') throw new TypeError('The callback is not a function.'); $.queue(() => guard(f)); };
let seen = '';
/// What is due now, to be done one after the other with a breath in between.
const work = [];
function next() {
    const f = work.shift();
    if (f) f();
    return work.length > 0;
}
function tick() {
    const t = now();
    const due = [...timers].filter(([, v]) => v.at <= t).sort((a, b) => a[1].at - b[1].at || a[0] - b[0]);
    for (const [id, v] of due) {
        if (!timers.has(id)) continue;
        if (v.every >= 0) v.at = max(v.at + v.every, t + 1); else timers.delete(id);
        work.push(() => { if (v.every >= 0 && !timers.has(id)) return; depth = v.depth; guard(() => v.f.apply(G, v.args)); depth = 0; });
    }
    const view = $.view(), place = view.join();
    if (place !== seen) {
        const old = seen.split(',');
        const first = seen === '';
        seen = place;
        if (!first) {
            if (old[0] !== str(view[0]) || old[1] !== str(view[1])) fire(G, 'resize'), queries.forEach((q) => q.look());
            if (old[3] !== str(view[3]) || old[4] !== str(view[4])) fire(document, 'scroll', bubbling);
        }
    }
    for (const id of $.moved()) fire(wrap(id), 'scroll');
    if (frames.length && now() >= lastFrame + 15) {
        const all = frames;
        frames = [];
        lastFrame = now();
        for (const [, f] of all) work.push(() => guard(() => f(lastFrame)));
    }
    if (now() >= lookAt && mustLook()) work.push(lookAll);
    if (idle.length) {
        const all = idle;
        idle = [];
        for (const [, f] of all) work.push(() => guard(() => f({ didTimeout: false, timeRemaining: () => 10 })));
    }
    work.push(plan);
}
/// Asks to be called again when there is something to do.
function plan() {
    let next = Infinity;
    for (const v of timers.values()) next = min(next, v.at);
    if (frames.length) next = min(next, lastFrame + 16);
    if (idle.length) next = now();
    if (mustLook()) next = min(next, lookAt);
    if (next < Infinity) $.wake(max(0, next - now()));
}

// Addresses

class URLSearchParams {
    #list = []; #changed;
    constructor(init = '', changed) {
        this.#changed = changed;
        if (init !== null && typeof init === 'object') {
            if (init[Symbol.iterator]) for (const [k, v] of init) this.#list.push([str(k), str(v)]);
            else for (const k of keys(init)) this.#list.push([k, str(init[k])]);
        } else this.#read(str(init));
    }
    #read(text) {
        const plain = (s) => { s = s.replace(/\+/g, ' '); try { return decodeURIComponent(s); } catch { return s.replace(/(?:%[0-9a-f]{2})+/gi, (m) => { try { return decodeURIComponent(m); } catch { return m; } }); } };
        this.#list = text.replace(/^\?/, '').split('&').filter((p) => p).map((p) => { const i = p.indexOf('='); return i < 0 ? [plain(p), ''] : [plain(p.slice(0, i)), plain(p.slice(i + 1))]; });
    }
    static read(p, text) { p.#read(text); }
    #tell() { if (this.#changed) this.#changed(this.toString()); }
    get size() { return this.#list.length; }
    get(k) { const f = this.#list.find((p) => p[0] === str(k)); return f ? f[1] : null; }
    getAll(k) { return this.#list.filter((p) => p[0] === str(k)).map((p) => p[1]); }
    has(k, v) { return this.#list.some((p) => p[0] === str(k) && (v === undefined || p[1] === str(v))); }
    append(k, v) { this.#list.push([str(k), str(v)]); this.#tell(); }
    set(k, v) {
        k = str(k);
        const i = this.#list.findIndex((p) => p[0] === k);
        if (i < 0) this.#list.push([k, str(v)]); else this.#list[i][1] = str(v), this.#list = this.#list.filter((p, j) => j <= i || p[0] !== k);
        this.#tell();
    }
    delete(k, v) { this.#list = this.#list.filter((p) => p[0] !== str(k) || v !== undefined && p[1] !== str(v)); this.#tell(); }
    sort() { this.#list.sort((a, b) => a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0); this.#tell(); }
    forEach(f, t) { for (const [k, v] of this.#list) f.call(t, v, k, this); }
    keys() { return this.#list.map((p) => p[0]).values(); }
    values() { return this.#list.map((p) => p[1]).values(); }
    entries() { return this.#list.map((p) => [p[0], p[1]]).values(); }
    [Symbol.iterator]() { return this.entries(); }
    toString() { return this.#list.map((p) => p.map(formEncode).join('=')).join('&'); }
}
const readParams = URLSearchParams.read;
delete URLSearchParams.read;
const formEncode = (s) => encodeURIComponent(s.toWellFormed ? s.toWellFormed() : s).replace(/%20/g, '+').replace(/[!'()~]/g, (c) => '%' + c.charCodeAt(0).toString(16).toUpperCase());
class URL {
    #href; #params = null;
    constructor(text, base) {
        const u = $.url(str(text), base === undefined ? null : str(base));
        if (!u) throw new TypeError(`Failed to construct 'URL': Invalid URL`);
        this.#href = u[0];
    }
    static canParse(text, base) { return $.url(str(text), base === undefined ? null : str(base)) !== null; }
    static parse(text, base) { return URL.canParse(text, base) ? new URL(text, base) : null; }
    static createObjectURL(blob) {
        if (blob instanceof MediaSource) { const id = `blob:${location.origin}/${crypto.randomUUID()}`; filmSources.set(id, blob); return id; }
        return $.dataUrl(blob.type, bytesOf(blob));
    }
    static revokeObjectURL(id) { filmSources.delete(str(id)); }
    get href() { return this.#href; }
    set href(v) { this.#href = new URL(v).href; if (this.#params) readParams(this.#params, this.search); }
    static write(u, href) { u.#href = href; if (u.#params) readParams(u.#params, u.search); }
    get searchParams() { return this.#params || (this.#params = new URLSearchParams(this.search, (s) => { const u = $.setUrl(this.#href, 'search', s); if (u !== null) this.#href = u; })); }
    toString() { return this.#href; }
    toJSON() { return this.#href; }
}
const writeUrl = URL.write;
delete URL.write;
addressParts(URL.prototype, (u) => u.href, writeUrl);
class Location {
    get href() { return $.address(); }
    set href(v) { this.assign(v); }
    assign(v) { visit(v, false); }
    replace(v) { visit(v, true); }
    reload() { $.reload(); }
    get ancestorOrigins() { return above.map((a) => a.origin); }
    toString() { return this.href; }
}
function visit(v, replace) {
    v = str(v);
    if (/^\s*javascript:/i.test(v)) return later(() => (0, eval)(v.replace(/^\s*javascript:/i, '')));
    const u = $.url(v, $.base());
    if (!u) fail('SyntaxError', `'${v}' is not a valid URL.`);
    $.go(u[0], replace || ready !== 'complete');
}
addressParts(Location.prototype, () => $.address(), (l, u) => { if (u !== $.address()) visit(u, false); });
const location = new Location();
let state = null;
class History {
    get length() { return $.historyLength(); }
    get state() { return state; }
    get scrollRestoration() { return 'auto'; }
    set scrollRestoration(v) {}
    back() { $.travel(-1); }
    forward() { $.travel(1); }
    go(n = 0) { if (n) $.travel(n | 0); else $.reload(); }
    #change(s, url, replace) {
        const u = url == null ? null : $.url(str(url), $.base());
        if (u && u[10] !== location.origin || url != null && !u) fail('SecurityError', `A history state object with URL '${url}' cannot be created in a document with origin '${location.origin}'.`);
        s = structuredClone(s);
        $.pushState(u ? u[0] : null, s === undefined ? 'null' : JSON.stringify(s) ?? 'null', replace);
        state = s;
    }
    pushState(s, title, url) { this.#change(s, url, false); }
    replaceState(s, title, url) { this.#change(s, url, true); }
}
const history = new History();

// The network

const latin = (s) => { const out = new Uint8Array(s.length); for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i); return out; };
class TextEncoder {
    get encoding() { return 'utf-8'; }
    encode(s = '') { return $.encode(str(s)); }
    encodeInto(s, to) { const b = $.encode(str(s)); const n = min(b.length, to.length); to.set(b.subarray(0, n)); return { read: s.length, written: n }; }
}
class TextDecoder {
    #label; #kept = null;
    constructor(label = 'utf-8') { this.#label = lower(label); }
    get encoding() { return this.#label === 'utf8' ? 'utf-8' : this.#label; }
    get fatal() { return false; }
    get ignoreBOM() { return false; }
    decode(b, o) {
        if (b === undefined) b = new Uint8Array();
        // What a character still lacks may come with the next part.
        if (this.#kept) { const all = $.bytes(b), whole = new Uint8Array(this.#kept.length + all.length); whole.set(this.#kept); whole.set(all, this.#kept.length); b = whole; this.#kept = null; }
        if (o && o.stream) {
            const all = $.bytes(b);
            let cut = all.length;
            for (let i = 1; i <= 3 && i <= all.length; i++) { const c = all[all.length - i]; if (c >= 0xc0) { if ((c >= 0xf0 ? 4 : c >= 0xe0 ? 3 : 2) > i) cut = all.length - i; break; } if (c < 0x80) break; }
            if (cut < all.length) this.#kept = all.slice(cut), b = all.slice(0, cut);
        }
        return $.decode(b, this.#label);
    }
}
class Blob {
    // Either bytes, or a part of a file that someone chose: its number, start and end.
    #bytes; #type; #disk = null;
    constructor(parts = [], o) {
        const all = [...parts].map((p) => p instanceof Blob ? p.#all() : p instanceof ArrayBuffer || ArrayBuffer.isView(p) ? $.bytes(p) : $.encode(str(p)));
        const out = new Uint8Array(all.reduce((n, p) => n + p.length, 0));
        let at = 0;
        for (const p of all) out.set(p, at), at += p.length;
        this.#bytes = out;
        this.#type = lower(Object(o).type || '');
    }
    #all() {
        if (!this.#disk) return this.#bytes;
        return $.readFile(...this.#disk) || fail('NotReadableError', 'The requested file could not be read, typically due to permission problems that have occurred after a reference to a file was acquired.');
    }
    static bytes(b) { return b.#all(); }
    static onDisk(b, id, from, to) { b.#disk = [id, from, to]; b.#bytes = null; return b; }
    static disk(b) { return b.#disk; }
    get size() { return this.#disk ? this.#disk[2] - this.#disk[1] : this.#bytes.length; }
    get type() { return this.#type; }
    slice(a = 0, b = this.size, type) {
        if (!this.#disk) return new Blob([this.#bytes.slice(a, b)], { type });
        const n = this.size, at = (i) => (i = Math.trunc(+i) || 0, i < 0 ? max(n + i, 0) : min(i, n)), from = at(a);
        return onDisk(new Blob([], { type }), this.#disk[0], this.#disk[1] + from, this.#disk[1] + max(at(b), from));
    }
    async text() { return $.decode(this.#all(), 'utf-8'); }
    async arrayBuffer() { return this.#all().slice().buffer; }
    async bytes() { return this.#all().slice(); }
    stream() { return new Response(this).body; }
}
const { bytes: bytesOf, onDisk, disk: diskOf } = Blob;
for (const k of ['bytes', 'onDisk', 'disk']) delete Blob[k];
class File extends Blob {
    constructor(parts, name, o) { super(parts, o); this.name = str(name); this.lastModified = Object(o).lastModified ?? Date.now(); }
    get webkitRelativePath() { return ''; }
}
class FileList {
    constructor() { throw new TypeError('Illegal constructor'); }
    item(i) { return this[i] || null; }
    *[Symbol.iterator]() { for (let i = 0; i < this.length; i++) yield this[i]; }
}
function fileList(files) {
    const out = Object.create(FileList.prototype);
    files.forEach((f, i) => { out[i] = f; });
    defineProperty(out, 'length', { value: files.length, configurable: true });
    return out;
}
/// The files of a field: the same objects as long as they are the same files.
const chosenFiles = new WeakMap();
function filesOf(e) {
    const all = $.files(idOf(e)), known = chosenFiles.get(e), files = [], ids = [];
    for (let i = 0; i < all.length; i += 5) ids.push(all[i]);
    const key = ids.join();
    if (known && known[0] === key) return known[1];
    for (let i = 0; i < all.length; i += 5) files.push(onDisk(new File([], all[i + 1], { type: all[i + 2], lastModified: all[i + 4] }), all[i], 0, all[i + 3]));
    const list = fileList(files);
    chosenFiles.set(e, [key, list]);
    return list;
}
function putFiles(e, list) {
    if (list === null) return;
    if (!(list instanceof FileList)) throw new TypeError("Failed to set the 'files' property on 'HTMLInputElement': Failed to convert value to 'FileList'.");
    const files = [...list];
    if (!files.length) $.setValue(idOf(e), '');
    files.forEach((f, i) => { const d = diskOf(f), whole = d && d[1] === 0; $.putFile(idOf(e), i === 0, whole ? d[0] : -1, whole ? null : bytesOf(f), f.name, f.type, f.lastModified); });
    const all = $.files(idOf(e)), ids = [];
    for (let i = 0; i < all.length; i += 5) ids.push(all[i]);
    chosenFiles.set(e, [ids.join(), fileList(files)]);
}
class DataTransferItem {
    constructor(kind, type, value) { this.kind = kind; this.type = type; hide(this, { value }); }
    getAsFile() { return this.kind === 'file' ? this.value : null; }
    getAsString(f) { if (this.kind === 'string') later(() => f(this.value)); }
    webkitGetAsEntry() { return null; }
}
class DataTransferItemList {
    #all = [];
    #show() { for (let i = 0; i <= this.#all.length; i++) if (i < this.#all.length) this[i] = this.#all[i]; else delete this[i]; }
    get length() { return this.#all.length; }
    add(data, type) {
        if (!(data instanceof File) && this.#all.some((i) => i.kind === 'string' && i.type === lower(type))) fail('NotSupportedError', `An item already exists for type '${type}'.`);
        const i = data instanceof File ? new DataTransferItem('file', data.type, data) : new DataTransferItem('string', lower(type), str(data));
        this.#all.push(i); this.#show();
        return i;
    }
    remove(i) { this.#all.splice(i, 1); this.#show(); }
    clear() { this.#all = []; this.#show(); }
    [Symbol.iterator]() { return this.#all.values(); }
}
const plainKind = (t) => { t = lower(t); return t === 'text' ? 'text/plain' : t === 'url' ? 'text/uri-list' : t; };
class DataTransfer {
    dropEffect = 'none'; effectAllowed = 'none'; items = new DataTransferItemList(); #list = null;
    get files() { const now = [...this.items].filter((i) => i.kind === 'file').map((i) => i.value); if (!this.#list || this.#list.length !== now.length || now.some((f, i) => f !== this.#list[i])) this.#list = fileList(now); return this.#list; }
    get types() { const all = [...this.items], out = all.filter((i) => i.kind === 'string').map((i) => i.type); if (all.length > out.length) out.push('Files'); return out; }
    #find(t) { return [...this.items].findIndex((i) => i.kind === 'string' && i.type === plainKind(t)); }
    getData(t) { const i = this.#find(t); return i < 0 ? '' : this.items[i].value; }
    setData(t, v) { this.clearData(t); this.items.add(str(v), plainKind(t)); }
    clearData(t) { if (t === undefined) { for (let i = this.items.length; i--;) if (this.items[i].kind === 'string') this.items.remove(i); return; } const i = this.#find(t); if (i >= 0) this.items.remove(i); }
    setDragImage() {}
}
class FileReader extends EventTarget {
    readyState = 0; result = null; error = null; #turn = 0;
    #read(b, f) { if (!(b instanceof Blob)) throw new TypeError("Failed to read: parameter 1 is not of type 'Blob'."); if (this.readyState === 1) fail('InvalidStateError', 'The object is already busy reading Blobs.'); this.readyState = 1; fire(this, 'loadstart', {}, ProgressEvent); const turn = ++this.#turn; later(() => {
        if (turn !== this.#turn) return;
        let type = 'load';
        try { this.result = f(bytesOf(b)); } catch (e) { this.error = e; type = 'error'; }
        this.readyState = 2;
        const p = { lengthComputable: true, loaded: b.size, total: b.size };
        if (type === 'load') fire(this, 'progress', p, ProgressEvent);
        fire(this, type, p, ProgressEvent); fire(this, 'loadend', p, ProgressEvent);
    }); }
    readAsText(b) { this.#read(b, (d) => $.decode(d, 'utf-8')); }
    readAsArrayBuffer(b) { this.#read(b, (d) => d.slice().buffer); }
    readAsDataURL(b) { this.#read(b, (d) => $.dataUrl(b.type, d)); }
    readAsBinaryString(b) { this.#read(b, (d) => atob($.dataUrl('', d).split(',')[1])); }
    abort() { if (this.readyState !== 1) return; this.#turn++; this.readyState = 2; this.result = null; fire(this, 'abort', {}, ProgressEvent); fire(this, 'loadend', {}, ProgressEvent); }
}
hide(FileReader, { EMPTY: 0, LOADING: 1, DONE: 2 });
hide(FileReader.prototype, { EMPTY: 0, LOADING: 1, DONE: 2 });
onEvents(FileReader.prototype, 'load loadend loadstart error progress abort');
class FormData {
    #list = [];
    constructor(form, by) {
        if (form === undefined) return;
        const all = $.entries(idOf(form), by ? idOf(by) : -1);
        const files = new Map();
        for (const e of wrapAll($.controls(idOf(form)))) if (e.type === 'file') { const ids = $.files(idOf(e)), list = filesOf(e); for (let i = 0; i < list.length; i++) files.set(str(ids[i * 5]), list[i]); }
        for (let i = 0; i < all.length; i += 3) this.#list.push([all[i], all[i + 2] === '' ? all[i + 1] : files.get(all[i + 2]) || new File([], '', { type: 'application/octet-stream' })]);
    }
    static list(f) { return f.#list; }
    #value(v, name) { return v instanceof Blob ? v instanceof File && name === undefined ? v : new File([v], name === undefined ? 'blob' : name, { type: v.type }) : str(v); }
    append(k, v, name) { this.#list.push([str(k), this.#value(v, name)]); }
    set(k, v, name) { const i = this.#list.findIndex((p) => p[0] === str(k)); if (i < 0) return this.append(k, v, name); this.#list[i][1] = this.#value(v, name); this.#list = this.#list.filter((p, j) => j <= i || p[0] !== str(k)); }
    get(k) { const f = this.#list.find((p) => p[0] === str(k)); return f ? f[1] : null; }
    getAll(k) { return this.#list.filter((p) => p[0] === str(k)).map((p) => p[1]); }
    has(k) { return this.#list.some((p) => p[0] === str(k)); }
    delete(k) { this.#list = this.#list.filter((p) => p[0] !== str(k)); }
    forEach(f, t) { for (const [k, v] of this.#list) f.call(t, v, k, this); }
    keys() { return this.#list.map((p) => p[0]).values(); }
    values() { return this.#list.map((p) => p[1]).values(); }
    entries() { return this.#list.map((p) => [p[0], p[1]]).values(); }
    [Symbol.iterator]() { return this.entries(); }
}
const fieldsOf = FormData.list;
delete FormData.list;
/// The bytes of whatever is to be sent, and what kind of content that is.
function content(body) {
    if (body == null) return [null, null];
    if (typeof body === 'string') return [$.encode(body), 'text/plain;charset=UTF-8'];
    if (body instanceof URLSearchParams) return [$.encode(body.toString()), 'application/x-www-form-urlencoded;charset=UTF-8'];
    if (body instanceof Blob) return [bytesOf(body), body.type || null];
    if (body instanceof ArrayBuffer || ArrayBuffer.isView(body)) return [$.bytes(body), null];
    if (body instanceof FormData) {
        const mark = '----DustFormBoundary' + Math.random().toString(36).slice(2) + Math.random().toString(36).slice(2), parts = [];
        const name = (s) => s.replace(/\r?\n/g, '%0D%0A').replace(/"/g, '%22');
        for (const [k, v] of fieldsOf(body)) {
            if (v instanceof Blob) parts.push(`--${mark}\r\nContent-Disposition: form-data; name="${name(k)}"; filename="${name(v.name)}"\r\nContent-Type: ${v.type || 'application/octet-stream'}\r\n\r\n`, v, '\r\n');
            else parts.push(`--${mark}\r\nContent-Disposition: form-data; name="${name(k)}"\r\n\r\n${v}\r\n`);
        }
        parts.push(`--${mark}--\r\n`);
        return [bytesOf(new Blob(parts)), 'multipart/form-data; boundary=' + mark];
    }
    return [$.encode(str(body)), 'text/plain;charset=UTF-8'];
}
const waiting = new Map();
let asked = 0;
function ask(method, url, headers, body, fresh, done) {
    const id = ++asked;
    waiting.set(id, done);
    $.request(id, method, url, headers, body, fresh);
    return id;
}
function answered(id, status, text, url, headers, body) {
    const done = waiting.get(id);
    waiting.delete(id);
    if (done) done(status, text, url, headers, body);
}
class Headers {
    #map = new Map();
    constructor(init) {
        if (init == null) return;
        if (init instanceof Headers) for (const [k, v] of init) this.append(k, v);
        else if (init[Symbol.iterator]) for (const [k, v] of init) this.append(k, v);
        else for (const k of keys(init)) this.append(k, init[k]);
    }
    static #name(k) { k = lower(k); if (!/^[\w!#$%&'*+.^`|~-]+$/.test(k)) throw new TypeError('Invalid name'); return k; }
    append(k, v) { k = Headers.#name(k); v = str(v).trim(); const old = this.#map.get(k); this.#map.set(k, old === undefined ? v : old + ', ' + v); }
    set(k, v) { this.#map.set(Headers.#name(k), str(v).trim()); }
    get(k) { return this.#map.get(lower(k)) ?? null; }
    has(k) { return this.#map.has(lower(k)); }
    delete(k) { this.#map.delete(lower(k)); }
    getSetCookie() { return []; }
    forEach(f, t) { for (const [k, v] of this) f.call(t, v, k, this); }
    #sorted() { return [...this.#map].sort((a, b) => a[0] < b[0] ? -1 : 1); }
    keys() { return this.#sorted().map((p) => p[0]).values(); }
    values() { return this.#sorted().map((p) => p[1]).values(); }
    entries() { return this.#sorted().values(); }
    [Symbol.iterator]() { return this.entries(); }
}
const flat = (headers) => { const out = []; for (const [k, v] of headers) out.push(k, v); return out; };
class Body {
    #bytes = null; #used = false; #stream = null;
    constructor(body, headers) {
        const [bytes, type] = content(body);
        this.#bytes = bytes;
        if (type && !headers.has('content-type')) headers.set('content-type', type);
    }
    static raw(b) { return b.#bytes; }
    get bodyUsed() { return this.#used; }
    get body() {
        if (this.#bytes === null) return null;
        return this.#stream || (this.#stream = new ReadableStream({ start: (c) => { if (this.#bytes.length) c.enqueue(this.#bytes); c.close(); } }, () => { this.#used = true; }));
    }
    async #take() {
        if (this.#used) throw new TypeError('body stream already read');
        this.#used = true;
        return this.#bytes || new Uint8Array();
    }
    async text() { return $.decode(await this.#take(), 'utf-8'); }
    async json() { return JSON.parse($.decode(await this.#take(), 'utf-8')); }
    async arrayBuffer() { return (await this.#take()).slice().buffer; }
    async bytes() { return (await this.#take()).slice(); }
    async blob() { return new Blob([await this.#take()], { type: this.headers.get('content-type') || '' }); }
    async formData() { const f = new FormData(); for (const [k, v] of new URLSearchParams(await this.text())) f.append(k, v); return f; }
}
const rawBody = Body.raw;
delete Body.raw;
class ReadableStream {
    #parts = []; #closed = false; #error; #locked = false; #wanting = []; #source; #read;
    constructor(source = {}, read) {
        this.#source = source;
        this.#read = read;
        const c = this.#controller();
        if (source.start) source.start(c);
    }
    #controller() {
        const wake = () => { while (this.#wanting.length && (this.#parts.length || this.#closed || this.#error)) this.#serve(this.#wanting.shift()); };
        return this.#source.c || (this.#source.c = { enqueue: (v) => { this.#parts.push(v); wake(); }, close: () => { this.#closed = true; wake(); }, error: (e) => { this.#error = { e }; wake(); }, desiredSize: 1 });
    }
    #serve(p) { if (this.#parts.length) p.resolve({ value: this.#parts.shift(), done: false }); else if (this.#error) p.reject(this.#error.e); else p.resolve({ value: undefined, done: true }); }
    get locked() { return this.#locked; }
    getReader() {
        if (this.#locked) throw new TypeError('ReadableStreamDefaultReader constructor can only accept readable streams that are not yet locked to a reader');
        this.#locked = true;
        if (this.#read) this.#read();
        const s = this, closed = Promise.resolve();
        return {
            closed,
            read() { const p = Promise.withResolvers(); if (s.#parts.length || s.#closed || s.#error) s.#serve(p); else { s.#wanting.push(p); if (s.#source.pull) Promise.resolve(s.#source.pull(s.#controller())).catch((e) => s.#controller().error(e)); } return p.promise; },
            cancel() { s.#closed = true; s.#parts = []; return Promise.resolve(); },
            releaseLock() { s.#locked = false; },
        };
    }
    cancel() { this.#closed = true; this.#parts = []; return Promise.resolve(); }
    async *[Symbol.asyncIterator]() { const r = this.getReader(); for (let p; !(p = await r.read()).done; ) yield p.value; }
    tee() { const parts = this.#parts.slice(), make = () => new ReadableStream({ start(c) { parts.forEach((p) => c.enqueue(p)); c.close(); } }); return [make(), make()]; }
    pipeThrough(t) { (async () => { const w = t.writable.getWriter(); for await (const v of this) await w.write(v); await w.close(); })(); return t.readable; }
}
class Request extends Body {
    constructor(input, init) {
        init = Object(init);
        const from = input instanceof Request ? input : null, headers = new Headers(init.headers || from && from.headers);
        super(init.body !== undefined ? init.body : from && rawBody(from), headers);
        const u = from ? [from.url] : $.url(str(input), $.base());
        if (!u) throw new TypeError(`Failed to parse URL from ${input}`);
        const method = str(init.method || from && from.method || 'GET');
        for (const [k, v] of [['url', u[0]], ['method', /^(get|post|put|delete|head|options)$/i.test(method) ? upper(method) : method], ['headers', headers], ['signal', init.signal || from && from.signal || new AbortController().signal], ['mode', init.mode || 'cors'], ['credentials', init.credentials || 'same-origin'], ['cache', init.cache || from && from.cache || 'default'], ['redirect', init.redirect || 'follow'], ['referrer', 'about:client'], ['destination', ''], ['integrity', ''], ['keepalive', false]]) defineProperty(this, k, { value: v, enumerable: true, configurable: true });
        if ((this.method === 'GET' || this.method === 'HEAD') && init.body != null) throw new TypeError("Failed to construct 'Request': Request with GET/HEAD method cannot have body.");
    }
    clone() { return new Request(this); }
}
class Response extends Body {
    #info;
    constructor(body = null, init, info) {
        init = Object(init);
        const headers = new Headers(init.headers);
        super(body, headers);
        this.#info = { status: init.status === undefined ? 200 : init.status, statusText: str(init.statusText ?? ''), headers, url: '', redirected: false, type: 'default', ...info };
    }
    get status() { return this.#info.status; }
    get statusText() { return this.#info.statusText; }
    get ok() { return this.status >= 200 && this.status < 300; }
    get headers() { return this.#info.headers; }
    get url() { return this.#info.url; }
    get redirected() { return this.#info.redirected; }
    get type() { return this.#info.type; }
    clone() { if (this.bodyUsed) throw new TypeError('Response body is already used'); return new Response(rawBody(this), this.#info, this.#info); }
    static json(v, init) { const r = new Response(JSON.stringify(v), init); r.headers.set('content-type', 'application/json'); return r; }
    static error() { return new Response(null, { status: 0 }, { type: 'error' }); }
    static redirect(url, status = 302) { return new Response(null, { status, headers: { location: url } }); }
}
const texts = { 200: 'OK', 201: 'Created', 202: 'Accepted', 204: 'No Content', 206: 'Partial Content', 301: 'Moved Permanently', 302: 'Found', 304: 'Not Modified', 400: 'Bad Request', 401: 'Unauthorized', 403: 'Forbidden', 404: 'Not Found', 405: 'Method Not Allowed', 409: 'Conflict', 410: 'Gone', 422: 'Unprocessable Content', 429: 'Too Many Requests', 500: 'Internal Server Error', 502: 'Bad Gateway', 503: 'Service Unavailable', 504: 'Gateway Timeout' };
function fetch(input, init) {
    return new Promise((done, no) => {
        const r = new Request(input, init);
        if (r.signal.aborted) return no(r.signal.reason);
        const id = ask(r.method, r.url, flat(r.headers), rawBody(r), /^(no-store|reload|no-cache)$/.test(r.cache), (status, error, url, headers, body) => {
            if (status === 0) return no(new TypeError('Failed to fetch' + (error ? ': ' + error : '')));
            const pairs = [];
            for (let i = 0; i < headers.length; i += 2) pairs.push([headers[i], headers[i + 1]]);
            const empty = status === 204 || status === 304;
            done(new Response(empty ? null : body, { status, statusText: texts[status] || '', headers: pairs }, { url, redirected: url !== r.url.replace(/#.*/, ''), type: 'basic' }));
        });
        r.signal.addEventListener('abort', () => { if (waiting.delete(id)) $.abort(id), no(r.signal.reason); });
    });
}
class AbortSignal extends EventTarget {
    #aborted = false; #reason = undefined;
    get aborted() { return this.#aborted; }
    get reason() { return this.#reason; }
    throwIfAborted() { if (this.#aborted) throw this.#reason; }
    static trip(s, reason) { if (s.#aborted) return; s.#aborted = true; s.#reason = reason === undefined ? new DOMException('signal is aborted without reason', 'AbortError') : reason; fire(s, 'abort'); }
    static abort(reason) { const s = new AbortSignal(); trip(s, reason); return s; }
    static timeout(ms) { const s = new AbortSignal(); setTimeout(() => trip(s, new DOMException('signal timed out', 'TimeoutError')), ms); return s; }
    static any(list) { const s = new AbortSignal(); for (const o of list) if (o.aborted) trip(s, o.reason); else o.addEventListener('abort', () => trip(s, o.reason)); return s; }
}
const trip = AbortSignal.trip;
delete AbortSignal.trip;
onEvents(AbortSignal.prototype, 'abort');
class AbortController {
    #signal = new AbortSignal();
    get signal() { return this.#signal; }
    abort(reason) { trip(this.#signal, reason); }
}
class XMLHttpRequestEventTarget extends EventTarget {}
onEvents(XMLHttpRequestEventTarget.prototype, 'load loadend loadstart error progress abort timeout');
class XMLHttpRequestUpload extends XMLHttpRequestEventTarget {}
class XMLHttpRequest extends XMLHttpRequestEventTarget {
    #state = 0; #method; #url; #async = true; #headers; #id = 0; #status = 0; #text = ''; #answer = null; #found = []; #address = ''; #type = ''; #made; #sent = false; #sending = 0; #upload = new XMLHttpRequestUpload();
    timeout = 0; withCredentials = false;
    get upload() { return this.#upload; }
    get readyState() { return this.#state; }
    get status() { return this.#status; }
    get statusText() { return this.#text; }
    get responseURL() { return this.#address; }
    get responseType() { return this.#type; }
    set responseType(v) { this.#type = str(v); }
    get responseText() { if (this.#type !== '' && this.#type !== 'text') fail('InvalidStateError', "The value is only accessible if the object's 'responseType' is '' or 'text'."); return this.#answer ? $.decode(this.#answer, 'utf-8') : ''; }
    get responseXML() { return this.#answer && /xml|html/.test(this.getResponseHeader('content-type') || '') ? newDocument($.decode(this.#answer, 'utf-8')) : null; }
    get response() {
        if (this.#type === '' || this.#type === 'text') return this.responseText;
        if (this.#state !== 4 || !this.#answer) return null;
        if (this.#made === undefined) {
            const b = this.#answer;
            this.#made = this.#type === 'json' ? (() => { try { return JSON.parse($.decode(b, 'utf-8')); } catch { return null; } })() : this.#type === 'arraybuffer' ? b.slice().buffer : this.#type === 'blob' ? new Blob([b], { type: this.getResponseHeader('content-type') || '' }) : this.#type === 'document' ? newDocument($.decode(b, 'utf-8')) : null;
        }
        return this.#made;
    }
    open(method, url, async = true) {
        const u = $.url(str(url), $.base());
        if (!u) fail('SyntaxError', "Failed to execute 'open' on 'XMLHttpRequest': Invalid URL");
        this.abort();
        this.#method = /^(get|post|put|delete|head|options)$/i.test(method) ? upper(str(method)) : str(method);
        this.#url = u[0];
        this.#async = !!async;
        this.#headers = new Headers();
        this.#status = 0;
        this.#answer = null;
        this.#made = undefined;
        this.#sent = false;
        this.#go(1);
    }
    #go(state) { this.#state = state; fire(this, 'readystatechange'); }
    setRequestHeader(k, v) { if (this.#state !== 1) fail('InvalidStateError', "The object's state must be OPENED."); this.#headers.append(k, v); }
    overrideMimeType() {}
    getResponseHeader(k) { k = lower(k); const out = []; for (let i = 0; i < this.#found.length; i += 2) if (this.#found[i] === k) out.push(this.#found[i + 1]); return out.length ? out.join(', ') : null; }
    getAllResponseHeaders() { let out = ''; for (let i = 0; i < this.#found.length; i += 2) out += `${this.#found[i]}: ${this.#found[i + 1]}\r\n`; return out; }
    #end(type) { const p = { loaded: this.#answer ? this.#answer.length : 0, total: this.#answer ? this.#answer.length : 0, lengthComputable: !!this.#answer }; if (type === 'load') fire(this, 'progress', p, ProgressEvent); fire(this, type, p, ProgressEvent); fire(this, 'loadend', p, ProgressEvent); }
    #done(status, error, url, headers, body) {
        this.#id = 0;
        if (status === 0) { this.#found = []; this.#go(4); return this.#end('error'); }
        if (this.#sending) { const p = { loaded: this.#sending, total: this.#sending, lengthComputable: true }; for (const t of ['progress', 'load', 'loadend']) fire(this.#upload, t, p, ProgressEvent); }
        this.#status = status;
        this.#text = texts[status] || '';
        this.#found = headers;
        this.#address = url;
        this.#go(2);
        this.#answer = body;
        this.#go(3);
        this.#go(4);
        this.#end('load');
    }
    send(body = null) {
        if (this.#state !== 1 || this.#sent) fail('InvalidStateError', "The object's state must be OPENED.");
        this.#sent = true;
        const [bytes, type] = this.#method === 'GET' || this.#method === 'HEAD' ? [null, null] : content(body);
        if (type && !this.#headers.has('content-type')) this.#headers.set('content-type', type);
        if (!this.#async) {
            const r = $.requestNow(this.#method, this.#url, flat(this.#headers), bytes);
            if (r[0] === 0) { this.#state = 4; fail('NetworkError', `Failed to execute 'send' on 'XMLHttpRequest': Failed to load '${this.#url}'.`); }
            return this.#done(...r);
        }
        fire(this, 'loadstart', {}, ProgressEvent);
        this.#sending = bytes ? bytes.length : 0;
        if (this.#sending) fire(this.#upload, 'loadstart', { loaded: 0, total: this.#sending, lengthComputable: true }, ProgressEvent);
        const id = this.#id = ask(this.#method, this.#url, flat(this.#headers), bytes, false, (...r) => this.#done(...r));
        if (this.timeout > 0) setTimeout(() => { if (this.#id === id && waiting.delete(id)) $.abort(id), this.#id = 0, this.#go(4), this.#end('timeout'); }, this.timeout);
    }
    abort() { if (this.#id && waiting.delete(this.#id)) { $.abort(this.#id); this.#id = 0; this.#status = 0; this.#go(4); this.#end('abort'); this.#state = 0; } }
}
onEvents(XMLHttpRequest.prototype, 'readystatechange');
for (const [k, v] of [['UNSENT', 0], ['OPENED', 1], ['HEADERS_RECEIVED', 2], ['LOADING', 3], ['DONE', 4]]) hide(XMLHttpRequest, { [k]: v }), hide(XMLHttpRequest.prototype, { [k]: v });
class WebSocket extends EventTarget {
    constructor(url) { super(); this.url = str(url); this.readyState = 0; this.protocol = ''; this.extensions = ''; this.bufferedAmount = 0; this.binaryType = 'blob'; later(() => { this.readyState = 3; fire(this, 'error'); fire(this, 'close'); }); }
    send() { fail('InvalidStateError', 'Still in CONNECTING state.'); }
    close() { this.readyState = 3; }
}
onEvents(WebSocket.prototype, 'open message error close');
hide(WebSocket, { CONNECTING: 0, OPEN: 1, CLOSING: 2, CLOSED: 3 });

// Keeping things

class Storage {
    #kind;
    constructor(kind) { if (kind !== 'local' && kind !== 'session') throw new TypeError('Illegal constructor'); this.#kind = kind; }
    get length() { return $.storeKeys(this.#kind).length; }
    key(i) { return $.storeKeys(this.#kind)[i] ?? null; }
    getItem(k) { return $.storeGet(this.#kind, str(k)); }
    setItem(k, v) { if (!$.storeSet(this.#kind, str(k), str(v))) fail('QuotaExceededError', `Failed to execute 'setItem' on 'Storage': Setting the value of '${k}' exceeded the quota.`); }
    removeItem(k) { $.storeRemove(this.#kind, str(k)); }
    clear() { for (const k of $.storeKeys(this.#kind)) $.storeRemove(this.#kind, k); }
}
function storage(kind) {
    const s = new Storage(kind);
    return new Proxy(s, {
        __proto__: null,
        get: (t, k) => typeof k === 'symbol' ? t[k] : k in t ? typeof t[k] === 'function' ? bound(t, k, t[k]) : t[k] : t.getItem(k) ?? undefined,
        set(t, k, v) { t.setItem(k, v); return true; },
        has: (t, k) => k in t || typeof k === 'string' && t.getItem(k) !== null,
        deleteProperty(t, k) { t.removeItem(k); return true; },
        ownKeys: () => $.storeKeys(kind),
        getOwnPropertyDescriptor(t, k) { const v = typeof k === 'string' ? t.getItem(k) : null; return v === null ? undefined : { value: v, writable: true, enumerable: true, configurable: true }; },
    });
}
const localStorage = storage('local'), sessionStorage = storage('session');

function structuredClone(v) {
    const known = new Map();
    const copy = (v) => {
        if (typeof v === 'function' || typeof v === 'symbol') fail('DataCloneError', `${String(v).slice(0, 40)} could not be cloned.`);
        if (v === null || typeof v !== 'object') return v;
        if (known.has(v)) return known.get(v);
        let out;
        const keep = (o) => { known.set(v, o); return o; };
        if (v instanceof Node || v === G) fail('DataCloneError', 'The object could not be cloned.');
        if (isArray(v)) { out = keep([]); for (const k of keys(v)) out[k] = copy(v[k]); out.length = v.length; return out; }
        if (v instanceof Date) return keep(new Date(v.getTime()));
        if (v instanceof RegExp) return keep(new RegExp(v.source, v.flags));
        if (v instanceof Map) { out = keep(new Map()); for (const [k, x] of v) out.set(copy(k), copy(x)); return out; }
        if (v instanceof Set) { out = keep(new Set()); for (const x of v) out.add(copy(x)); return out; }
        if (v instanceof ArrayBuffer) return keep(v.slice(0));
        if (ArrayBuffer.isView(v)) return keep(v instanceof DataView ? new DataView(v.buffer.slice(0), v.byteOffset, v.byteLength) : v.slice());
        if (v instanceof Boolean || v instanceof Number || v instanceof String) return keep(Object(v.valueOf()));
        if (v instanceof Blob || v instanceof MessagePort) return keep(v);
        if (v instanceof Error) { out = keep(new (G[v.name] instanceof Function && G[v.name].prototype instanceof Error ? G[v.name] : Error)(v.message)); out.stack = v.stack; return out; }
        out = keep({});
        for (const k of keys(v)) out[k] = copy(v[k]);
        return out;
    };
    return copy(v);
}

// The window

const queries = [];
class MediaQueryList extends EventTarget {
    #last; #media;
    constructor(media) { super(); this.#media = media; this.#last = this.matches; }
    get media() { return this.#media; }
    get matches() { return $.media(this.#media); }
    addListener(f) { this.addEventListener('change', f); }
    removeListener(f) { this.removeEventListener('change', f); }
    look() { const m = this.matches; if (m !== this.#last) this.#last = m, fire(this, 'change', { media: this.#media, matches: m }, MediaQueryListEvent); }
}
onEvents(MediaQueryList.prototype, 'change');
const matchMedia = (q) => { const l = new MediaQueryList(str(q)); queries.push(l); return l; };
class Screen {}
const screen = assign(new Screen(), {});
for (const k of ['width', 'height', 'availWidth', 'availHeight']) defineProperty(Screen.prototype, k, { get: () => $.screen()[/idth/.test(k) ? 0 : 1], enumerable: true });
hide(Screen.prototype, { colorDepth: 24, pixelDepth: 24, availLeft: 0, availTop: 0, orientation: { type: 'landscape-primary', angle: 0, addEventListener() {} } });
class MediaMetadata { constructor(o) { assign(this, { title: '', artist: '', album: '', artwork: [] }, o); } }
const mediaSession = { metadata: null, playbackState: 'none', setActionHandler() {}, setPositionState() {} };
const userActivation = { get isActive() { return gesture; }, get hasBeenActive() { return touched; } };
const mediaCapabilities = {
    decodingInfo(o) {
        const types = [o && o.video, o && o.audio].filter(Boolean), big = o && o.video && (o.video.width > 4096 || o.video.height > 4096);
        if (!types.length) return Promise.reject(new TypeError('The configuration has neither video nor audio.'));
        const supported = !big && !o.keySystemConfiguration && types.every((t) => canPlay(str(t.contentType), o.type === 'media-source') === 'probably');
        return Promise.resolve({ supported, smooth: supported, powerEfficient: false, configuration: o });
    },
    encodingInfo() { return Promise.resolve({ supported: false, smooth: false, powerEfficient: false }); },
};
class Navigator {
    get userAgent() { return $.agent(); }
    get appVersion() { return $.agent().replace(/^Mozilla\//, ''); }
    get appName() { return 'Netscape'; }
    get appCodeName() { return 'Mozilla'; }
    get product() { return 'Gecko'; }
    get productSub() { return '20030107'; }
    get vendor() { return ''; }
    get vendorSub() { return ''; }
    get platform() { return 'Win32'; }
    get language() { return $.language(); }
    get languages() { return Object.freeze([$.language(), $.language().split('-')[0]]); }
    get onLine() { return true; }
    get cookieEnabled() { return true; }
    get doNotTrack() { return null; }
    get hardwareConcurrency() { return 4; }
    get maxTouchPoints() { return 0; }
    get webdriver() { return false; }
    get pdfViewerEnabled() { return false; }
    get plugins() { return fixed([]); }
    get mimeTypes() { return fixed([]); }
    get clipboard() { return clipboard; }
    get permissions() { return permissions; }
    get userActivation() { return userActivation; }
    get mediaCapabilities() { return mediaCapabilities; }
    get mediaSession() { return mediaSession; }
    javaEnabled() { return false; }
    sendBeacon(url, body) { fetch(url, { method: 'POST', body, keepalive: true }).catch(() => {}); return true; }
    vibrate() { return false; }
}
const navigator = new Navigator();
const denied = (what) => Promise.reject(new DOMException(what, 'NotAllowedError'));
const clipboard = { writeText: (t) => gesture ? ($.copyText(str(t)), Promise.resolve()) : denied('Write permission denied.'), readText: () => denied('Read permission denied.'), write: () => denied('Write permission denied.'), read: () => denied('Read permission denied.') };
const permissions = { query: (o) => Promise.resolve(assign(new EventTarget(), { name: Object(o).name, state: 'denied', onchange: null })) };
const fonts = assign(new EventTarget(), { ready: null, status: 'loaded', size: 0, check: () => true, load: () => Promise.resolve([]), add() {}, delete() {}, has: () => false, forEach() {}, [Symbol.iterator]: () => [].values() });
fonts.ready = Promise.resolve(fonts);
class Performance extends EventTarget {
    now() { return now(); }
    get timeOrigin() { return $.origin(); }
    get timing() { const t = $.origin(); return { navigationStart: t, fetchStart: t, domainLookupStart: t, domainLookupEnd: t, connectStart: t, connectEnd: t, requestStart: t, responseStart: t, responseEnd: t, domLoading: t, domInteractive: t, domContentLoadedEventStart: t, domContentLoadedEventEnd: t, domComplete: t, loadEventStart: t, loadEventEnd: t }; }
    get navigation() { return { type: 0, redirectCount: 0 }; }
    get memory() { return { usedJSHeapSize: 0, totalJSHeapSize: 0, jsHeapSizeLimit: 0 }; }
    #entries = [];
    mark(name) { const e = { name: str(name), entryType: 'mark', startTime: now(), duration: 0, detail: null }; if (this.#entries.length < 1000) this.#entries.push(e); return e; }
    measure(name, a, b) { const at = (n, usual) => typeof n === 'string' ? this.#entries.findLast((e) => e.name === n)?.startTime ?? usual : usual, s = at(a, 0), e = { name: str(name), entryType: 'measure', startTime: s, duration: at(b, now()) - s, detail: null }; if (this.#entries.length < 1000) this.#entries.push(e); return e; }
    clearMarks(n) { this.#entries = this.#entries.filter((e) => e.entryType !== 'mark' || n !== undefined && e.name !== n); }
    clearMeasures(n) { this.#entries = this.#entries.filter((e) => e.entryType !== 'measure' || n !== undefined && e.name !== n); }
    clearResourceTimings() {}
    setResourceTimingBufferSize() {}
    getEntries() { return this.#entries.slice(); }
    getEntriesByType(t) { return this.#entries.filter((e) => e.entryType === t); }
    getEntriesByName(n) { return this.#entries.filter((e) => e.name === n); }
    toJSON() { return {}; }
}
const performance = new Performance();
const crypto = {
    getRandomValues(a) { const b = $.bytes(a), r = $.random(b.length); new Uint8Array(a.buffer, a.byteOffset, a.byteLength).set(r); return a; },
    randomUUID() { const b = $.random(16); b[6] = b[6] & 15 | 64; b[8] = b[8] & 63 | 128; return Array.from(b, (v, i) => (i === 4 || i === 6 || i === 8 || i === 10 ? '-' : '') + v.toString(16).padStart(2, '0')).join(''); },
};
const show = (v, depth = 0) => {
    if (typeof v === 'string') return depth ? JSON.stringify(v) : v;
    if (typeof v === 'function') return `function ${v.name}`;
    if (v === null || typeof v !== 'object') return String(v);
    try {
        if (v instanceof Error) return v.stack || String(v);
        if (v instanceof Element) return $.outer(idOf(v)).slice(0, 200);
        if (v instanceof Node) return v.nodeName;
        if (depth > 2) return isArray(v) ? '[…]' : '{…}';
        if (isArray(v)) return '[' + v.slice(0, 100).map((x) => show(x, depth + 1)).join(', ') + (v.length > 100 ? ', …' : '') + ']';
        if (v instanceof Date || v instanceof RegExp) return String(v);
        const name = v.constructor && v.constructor !== Object ? v.constructor.name + ' ' : '';
        return name + '{' + keys(v).slice(0, 50).map((k) => k + ': ' + show(v[k], depth + 1)).join(', ') + '}';
    } catch { return '{…}'; }
};
const message = (args) => {
    let i = 0;
    if (typeof args[0] === 'string' && /%[sdifoOc]/.test(args[0])) {
        i = 1;
        const text = args[0].replace(/%([sdifoOc%])/g, (m, c) => c === '%' ? '%' : i >= args.length ? m : c === 'c' ? (i++, '') : c === 'd' || c === 'i' ? parseInt(args[i++]) : c === 'f' ? +args[i++] : show(args[i++]));
        return [text, ...args.slice(i).map((v) => show(v))].join(' ');
    }
    return args.map((v) => show(v)).join(' ');
};
const counts = new Map(), clocks = new Map();
const console = {
    group(...a) { if (a.length) $.log('log', message(a)); }, groupCollapsed(...a) { if (a.length) $.log('log', message(a)); }, groupEnd() {}, clear() {}, table(v) { $.log('log', show(v)); },
    assert(ok, ...a) { if (!ok) $.log('error', 'Assertion failed: ' + message(a)); }, dir(v) { $.log('log', show(v)); }, dirxml(v) { $.log('log', show(v)); },
    count(n = 'default') { counts.set(n, (counts.get(n) || 0) + 1); $.log('log', `${n}: ${counts.get(n)}`); }, countReset(n = 'default') { counts.delete(n); },
    time(n = 'default') { clocks.set(n, now()); }, timeEnd(n = 'default') { $.log('log', `${n}: ${(now() - clocks.get(n)).toFixed(2)} ms`); clocks.delete(n); }, timeLog(n = 'default') { $.log('log', `${n}: ${(now() - clocks.get(n)).toFixed(2)} ms`); }, timeStamp() {}, profile() {}, profileEnd() {},
    trace(...a) { $.log('log', message(a) + '\n' + new Error().stack.split('\n').slice(2).join('\n')); },
};
for (const level of ['log', 'info', 'debug', 'warn', 'error']) console[level] = { [level](...a) { $.log(level, message(a)); } }[level];

const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
function btoa(s) {
    s = str(s);
    let out = '';
    for (let i = 0; i < s.length; i += 3) {
        const a = s.charCodeAt(i), b = s.charCodeAt(i + 1), c = s.charCodeAt(i + 2);
        if (a > 255 || b > 255 || c > 255) fail('InvalidCharacterError', "Failed to execute 'btoa' on 'Window': The string to be encoded contains characters outside of the Latin1 range.");
        out += letters[a >> 2] + letters[(a & 3) << 4 | b >> 4] + (i + 1 < s.length ? letters[(b & 15) << 2 | c >> 6] : '=') + (i + 2 < s.length ? letters[c & 63] : '=');
    }
    return out;
}
function atob(s) {
    s = str(s).replace(/[\t\n\f\r ]/g, '');
    if (s.length % 4 === 0) s = s.replace(/==?$/, '');
    if (s.length % 4 === 1 || /[^A-Za-z0-9+\/]/.test(s)) fail('InvalidCharacterError', "Failed to execute 'atob' on 'Window': The string to be decoded is not correctly encoded.");
    let out = '', bits = 0, have = 0;
    for (let i = 0; i < s.length; i++) {
        bits = bits << 6 | letters.indexOf(s[i]);
        have += 6;
        if (have >= 8) have -= 8, out += String.fromCharCode(bits >> have & 255), bits &= (1 << have) - 1;
    }
    return out;
}
const portsOf = (o) => [...(isArray(o) ? o : Object(o).transfer || [])].filter((p) => p instanceof MessagePort);
class MessagePort extends EventTarget {
    // The other end is here, or in a window with a number, where the port has a name.
    #other = null; #far = null; #gone = null; #early = []; #open = false;
    static join(a, b) { a.#other = b; b.#other = a; }
    static take(port, data, ports) { port.#take(data, ports); }
    static from(window, name) { const p = new MessagePort(); p.#far = [window, name]; farPorts.set(name, p); return p; }
    /// Gives this end to another window. Says what it is called there.
    static give(port, window) {
        if (port.#far || !port.#other) {
            // What comes from far away goes on from here.
            const c = new MessageChannel();
            port.onmessage = (e) => c.port1.postMessage(e.data, [...e.ports]);
            c.port1.onmessage = (e) => port.postMessage(e.data, [...e.ports]);
            return givePort(c.port2, window);
        }
        const name = kin[0] + '-' + ++lastPort, other = port.#other;
        other.#other = null;
        other.#far = [window, name];
        farPorts.set(name, other);
        port.#gone = other.#far;
        for (const [data, ports] of port.#early) later(() => port.#take(data, ports));
        port.#early = [];
        return name;
    }
    postMessage(data, how) {
        const ports = portsOf(how);
        if (this.#far) return $.letter(this.#far[0], pack(data, ports, this.#far[0]), null, this.#far[1]);
        const to = this.#other, copy = structuredClone(data);
        if (to) later(() => to.#take(copy, ports));
    }
    #take(data, ports) {
        if (this.#gone) $.letter(this.#gone[0], pack(data, ports, this.#gone[0]), null, this.#gone[1]);
        else if (this.#open) fire(this, 'message', { data, ports }, MessageEvent);
        else this.#early.push([data, ports]);
    }
    start() { this.#open = true; const all = this.#early; this.#early = []; for (const [d, p] of all) this.#take(d, p); }
    close() { this.#other = this.#far = null; }
    get onmessage() { return handler(this, 'message'); }
    set onmessage(f) { set(this, 'message', f); this.start(); }
}
const { join: joinPorts, take: takeFrom, from: portFrom, give: givePort } = MessagePort;
for (const k of ['join', 'take', 'from', 'give']) delete MessagePort[k];
const farPorts = new Map();
let lastPort = 0;
class MessageChannel { constructor() { this.port1 = new MessagePort(); this.port2 = new MessagePort(); joinPorts(this.port1, this.port2); } }
// Other windows

const kin = (() => { const k = $.kin(); return [+k[0], k[1], k[2], k.slice(3)]; })();
/// The pages around this one, the nearest first.
const above = [];
for (let i = 0; i < kin[3].length; i += 3) above.push({ window: +kin[3][i], origin: kin[3][i + 1], own: !!kin[3][i + 2] });

/// Values as text, for another machine. What JSON has no word for is a list that begins with a
/// letter; things that come up again are numbers in the order in which they came up.
function pack(v, ports, to) {
    const known = new Map(), names = new Map();
    for (const p of ports || []) names.set(p, givePort(p, to));
    const base64 = (b) => $.dataUrl('', b).split(',')[1];
    const copy = (v) => {
        switch (typeof v) {
            case 'string': case 'boolean': return v;
            case 'number': return v !== v || v === Infinity || v === -Infinity || Object.is(v, -0) ? ['n', Object.is(v, -0) ? '-0' : String(v)] : v;
            case 'undefined': return ['u'];
            case 'bigint': return ['i', String(v)];
            case 'function': case 'symbol': fail('DataCloneError', `${String(v).slice(0, 40)} could not be cloned.`);
        }
        if (v === null) return v;
        if (known.has(v)) return ['=', known.get(v)];
        if (v instanceof Node || v === G || isFar(v)) fail('DataCloneError', 'The object could not be cloned.');
        known.set(v, known.size);
        const pairs = (v) => { const out = []; for (const k of keys(v)) out.push(k, copy(v[k])); return out; };
        if (isArray(v)) return ['a', v.length, pairs(v)];
        if (v instanceof Date) return ['d', copy(v.getTime())];
        if (v instanceof RegExp) return ['r', v.source, v.flags];
        if (v instanceof Map) return ['m', [...v].map(([k, x]) => [copy(k), copy(x)])];
        if (v instanceof Set) return ['s', [...v].map(copy)];
        if (v instanceof ArrayBuffer) return ['b', base64(new Uint8Array(v))];
        if (ArrayBuffer.isView(v)) return ['v', v[Symbol.toStringTag] || 'DataView', base64(new Uint8Array(v.buffer, v.byteOffset, v.byteLength))];
        if (v instanceof Boolean || v instanceof Number || v instanceof String) return ['w', copy(v.valueOf())];
        if (v instanceof File) return ['f', v.type, base64(bytesOf(v)), v.name, v.lastModified];
        if (v instanceof Blob) return ['f', v.type, base64(bytesOf(v))];
        if (v instanceof Error) return ['e', v.name, v.message];
        if (v instanceof MessagePort) { if (!names.has(v)) fail('DataCloneError', 'A MessagePort could not be cloned because it was not transferred.'); return ['p', names.get(v)]; }
        return ['o', pairs(v)];
    };
    const data = copy(v);
    return JSON.stringify([data, [...names.values()]]);
}
function unpack(text, from) {
    const [data, names] = JSON.parse(text), known = [], ports = new Map(names.map((n) => [n, portFrom(from, n)]));
    const bytes = (s) => { s = atob(s); const out = new Uint8Array(s.length); for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i); return out; };
    const read = (v) => {
        if (!isArray(v)) return v;
        const [kind, a, b, c, d] = v;
        const keep = (o) => { known.push(o); return o; };
        const fill = (o, list) => { for (let i = 0; i < list.length; i += 2) defineProperty(o, list[i], { value: read(list[i + 1]), writable: true, enumerable: true, configurable: true }); return o; };
        switch (kind) {
            case 'n': return Number(a);
            case 'u': return undefined;
            case 'i': return BigInt(a);
            case '=': return known[a];
            case 'a': { const out = keep([]); out.length = a; return fill(out, b); }
            case 'd': return keep(new Date(read(a)));
            case 'r': return keep(new RegExp(a, b));
            case 'm': { const out = keep(new Map()); for (const [k, x] of a) out.set(read(k), read(x)); return out; }
            case 's': { const out = keep(new Set()); for (const x of a) out.add(read(x)); return out; }
            case 'b': return keep(bytes(a).buffer);
            case 'v': return keep(a === 'Uint8Array' ? bytes(b) : new G[a](bytes(b).buffer));
            case 'w': return keep(Object(read(a)));
            case 'f': return keep(c === undefined ? new Blob([bytes(b)], { type: a }) : new File([bytes(b)], c, { type: a, lastModified: d }));
            case 'e': return keep(new (G[a] instanceof Function && G[a].prototype instanceof Error ? G[a] : Error)(b));
            case 'p': return keep(ports.get(a));
            default: return fill(keep({}), a);
        }
    };
    return { data: read(data), ports: [...ports.values()] };
}

/// Who may read a message, from what `postMessage` was given.
function readers(only) {
    only = only === undefined ? '/' : str(only);
    if (only === '*' || only === '/') return only === '*' ? null : '/';
    const u = $.url(only, null);
    if (!u) fail('SyntaxError', `Failed to execute 'postMessage' on 'Window': Invalid target origin '${only}' in a call to 'postMessage'.`);
    return u[10];
}
const windows = new Map(), farOnes = new WeakSet(), isFar = (v) => farOnes.has(v);
/// What scripts here see of another window: they can write to it and send it elsewhere.
function windowOf(n) {
    if (n === kin[0]) return G;
    if (windows.has(n)) return windows.get(n);
    const at = above.findIndex((a) => a.window === n);
    const element = () => at < 0 ? [...document.querySelectorAll('iframe')].find((e) => ($.frameWindow(idOf(e)) || [])[0] === n) : null;
    const own = () => { if (at >= 0) return above[at].own; const e = element(); return !!e && $.frameWindow(idOf(e))[1]; };
    const go = (url, replace) => { const u = $.url(str(url), $.base()); if (!u) fail('SyntaxError', `'${url}' is not a valid URL.`); $.steer(n, u[0], !!replace); };
    const refuse = () => fail('SecurityError', 'Blocked a frame with origin "' + kin[2] + '" from accessing a cross-origin frame.');
    const place = new Proxy({}, {
        get(t, k) {
            if (k === 'replace' || k === 'assign') return (url) => go(url, k === 'replace');
            if (typeof k === 'symbol' || k === 'then') return undefined;
            if (k === 'toString' || k === 'href') { const e = own() && element(); if (own()) { const href = e ? e.src || 'about:blank' : document.referrer; return k === 'href' ? href : () => href; } }
            return refuse();
        },
        set(t, k, v) { if (k !== 'href') refuse(); go(v, false); return true; },
    });
    const mine = {
        postMessage(data, only, moved) {
            const loose = only !== null && typeof only === 'object';
            $.letter(n, pack(data, portsOf(loose ? only : moved), n), readers(loose ? only.targetOrigin : only), null);
        },
        close() {}, focus() {}, blur() {}, opener: null, closed: false, length: 0,
        get window() { return w; }, get self() { return w; }, get frames() { return w; },
        get parent() { return at < 0 ? element() ? G : windowOf(above.length ? above[above.length - 1].window : kin[0]) : windowOf(above[min(at + 1, above.length - 1)].window); },
        get top() { return windowOf(above.length ? above[above.length - 1].window : kin[0]); },
        get location() { return place; }, set location(v) { go(v, false); },
    };
    const extra = {};
    const w = new Proxy(Object.create(Window.prototype), {
        get(t, k) {
            if (Object.hasOwn(mine, k)) return mine[k];
            if (k === Symbol.toStringTag) return 'Window';
            if (typeof k === 'symbol' || k === 'then') return undefined;
            if (!own()) return refuse();
            const e = element();
            if (k === 'document') return e ? e.contentDocument || undefined : undefined;
            if (k === 'frameElement') return e || null;
            if (k === 'origin') return kin[2];
            if (k === 'name') return e ? e.name : '';
            return extra[k];
        },
        set(t, k, v) { if (k === 'location') go(v, false); else if (own()) extra[k] = v; else refuse(); return true; },
        has(t, k) { return Object.hasOwn(mine, k) || own() && (k === 'document' || k in extra); },
        ownKeys: () => [], getOwnPropertyDescriptor: () => undefined, getPrototypeOf: () => null, setPrototypeOf: () => true,
        defineProperty(t, k, d) { if (!own()) refuse(); if ('value' in d) extra[k] = d.value; return true; }, deleteProperty(t, k) { return own() ? delete extra[k] : refuse(); },
    });
    farOnes.add(w);
    windows.set(n, w);
    return w;
}
const frameNamed = (k) => { const n = $.frameNamed(k); return n < 0 ? undefined : wrap(n).contentWindow; };

class BroadcastChannel extends EventTarget { constructor(name) { super(); this.name = str(name); } postMessage() {} close() {} }
onEvents(BroadcastChannel.prototype, 'message messageerror');

// Animations

class DocumentTimeline { get currentTime() { return now(); } }
const timeline = new DocumentTimeline();
/// Offsets that are missing spread evenly between the others.
function spread(all) {
    if (!all.length) return all;
    if (all[all.length - 1].at === null) all[all.length - 1].at = 1;
    if (all.length > 1 && all[0].at === null) all[0].at = 0;
    for (let i = 1; i < all.length; i++) {
        if (all[i].at !== null) continue;
        let j = i;
        while (all[j].at === null) j++;
        all[i].at = all[i - 1].at + (all[j].at - all[i - 1].at) / (j - i + 1);
    }
    return all;
}
const notProperties = new Set(['offset', 'easing', 'composite', 'computedOffset']);
function frameList(frames) {
    const offset = (v) => v === null || v === undefined ? null : +v;
    if (frames === null || frames === undefined) return [];
    if (typeof frames[Symbol.iterator] === 'function') {
        return spread([...frames].map((f) => ({ at: offset(f.offset), easing: f.easing, props: Object.entries(f).filter(([k, v]) => !notProperties.has(k) && v !== null && v !== undefined) })));
    }
    const list = (v) => Array.isArray(v) ? v : [v], out = [];
    const offsets = frames.offset === undefined ? [] : list(frames.offset), easings = frames.easing === undefined ? [] : list(frames.easing);
    for (const [k, v] of Object.entries(frames)) {
        if (notProperties.has(k) || v === null || v === undefined) continue;
        const values = list(v);
        out.push(...spread(values.map((one, i) => ({ at: offset(offsets[i]), easing: easings.length ? easings[i % easings.length] : undefined, props: [[k, one]] }))));
    }
    return out.sort((a, b) => a.at - b.at);
}
const frameText = (list) => list.map((f) => {
    const props = f.props.map(([k, v]) => [kebab(k), str(v)]).filter(([k, v]) => !/[{};]/.test(k + v));
    if (f.easing !== undefined && !/[{};]/.test(f.easing)) props.push(['animation-timing-function', f.easing]);
    return f.at * 100 + '%{' + props.map(([k, v]) => k + ':' + v).join(';') + '}';
}).join('');
class KeyframeEffect {
    #frames; #timing = { delay: 0, endDelay: 0, fill: 'auto', iterationStart: 0, iterations: 1, duration: 'auto', direction: 'normal', easing: 'linear' };
    constructor(target, frames, options) {
        this.target = target || null;
        this.pseudoElement = options && options.pseudoElement || null;
        this.#frames = frameList(frames);
        this.updateTiming(typeof options === 'number' ? { duration: options } : options);
    }
    getKeyframes() { return this.#frames.map((f) => assign({ offset: f.at, computedOffset: f.at, easing: f.easing || 'linear', composite: 'auto' }, Object.fromEntries(f.props))); }
    setKeyframes(frames) { this.#frames = frameList(frames); this.changed && this.changed(true); }
    getTiming() { return { ...this.#timing }; }
    getComputedTiming() {
        const t = this.getTiming(), duration = +t.duration || 0;
        return { ...t, duration, fill: t.fill === 'auto' ? 'none' : t.fill, activeDuration: duration && duration * t.iterations, endTime: max(0, t.delay + (duration && duration * t.iterations) + t.endDelay) };
    }
    updateTiming(o) {
        for (const k of keys(this.#timing)) if (o && o[k] !== undefined) this.#timing[k] = o[k];
        if (this.#timing.duration < 0 || this.#timing.iterations < 0) throw new TypeError('duration and iterations must not be negative');
        this.changed && this.changed(false);
    }
}
eventKind('AnimationPlaybackEvent', Event, { currentTime: null, timelineTime: null });
let moves = 0;
/// Those that go on, or have ended and still show.
const alive = new Set();
class Animation extends EventTarget {
    #effect; #number = ++moves; #held = null; #start = null; #rate = 1; #timer = 0; #shown = false; #done; #finished; #over = false;
    constructor(effect = null, line = timeline) {
        super();
        this.id = '';
        this.timeline = line;
        this.#renew();
        this.effect = effect;
    }
    #renew() { let yes, no; this.#finished = new Promise((a, b) => { yes = a; no = b; }); this.#finished.catch(() => {}); this.#done = [yes, no]; this.#over = false; }
    get effect() { return this.#effect; }
    set effect(e) { this.#hide(); this.#effect = e; if (e) e.changed = (frames) => { if (frames) this.#shown = false; if (this.playState !== 'idle') this.#go(); }; }
    get #end() { return this.#effect ? this.#effect.getComputedTiming().endTime : 0; }
    get ready() { return Promise.resolve(this); }
    get finished() { return this.#finished; }
    get pending() { return false; }
    get replaceState() { return 'active'; }
    get playbackRate() { return this.#rate; }
    set playbackRate(v) { const t = this.currentTime; this.#rate = +v; if (t !== null) this.currentTime = t; }
    updatePlaybackRate(v) { this.playbackRate = v; }
    get startTime() { return this.#start; }
    set startTime(v) { if (v === null) return this.pause(); this.#held = null; this.#start = +v; this.#go(); }
    get currentTime() { return this.#held !== null ? this.#held : this.#start === null ? null : (now() - this.#start) * this.#rate; }
    set currentTime(v) {
        if (v === null) return;
        if (this.#held !== null || this.#start === null) this.#held = +v; else this.#start = now() - v / (this.#rate || 1);
        this.#go();
    }
    get playState() {
        const t = this.currentTime;
        if (t === null) return 'idle';
        if (this.#start === null) return 'paused';
        return this.#rate > 0 && t >= this.#end || this.#rate < 0 && t <= 0 ? 'finished' : 'running';
    }
    #hide() { if (this.#shown) $.animateNot(idOf(this.#effect.target), this.#number); this.#shown = false; alive.delete(this); }
    /// Has it shown as it is now, and wakes up when it ends.
    #go() {
        clearTimeout(this.#timer);
        const e = this.#effect, state = this.playState, t = this.currentTime;
        if (state === 'idle') return this.#hide();
        if (state !== 'finished' && this.#over) this.#renew();
        if (e && e.target && !e.pseudoElement) {
            const c = e.getComputedTiming(), fast = Math.abs(this.#rate) || 1, held = state !== 'running' || this.#rate === 0;
            if (state === 'finished' && c.fill !== 'both' && c.fill !== (this.#rate > 0 ? 'forwards' : 'backwards')) this.#hide();
            else {
                // Backwards is the same as forwards the other way around.
                const back = this.#rate < 0 && !held;
                const ways = { normal: 'reverse', reverse: 'normal', alternate: 'alternate-reverse', 'alternate-reverse': 'alternate' };
                const way = !back ? c.direction : c.direction.startsWith('alternate') && c.iterations % 2 === 0 ? c.direction : ways[c.direction] || 'reverse';
                const at = back ? c.endTime - t : t, delay = back ? c.endDelay : c.delay;
                $.animate(idOf(e.target), this.#number, this.#shown ? null : frameText(this.#frames), c.duration / fast, delay / fast, +c.iterations, way, state === 'finished' && c.fill !== 'none' ? 'both' : c.fill, c.easing, at / fast, held);
                this.#shown = true;
                alive.add(this);
            }
        }
        if (state === 'finished') return this.#finish();
        const left = (this.#rate > 0 ? this.#end - t : t) / Math.abs(this.#rate);
        if (state === 'running' && left < 1e9) this.#timer = setTimeout(() => this.#go(), max(0, left));
    }
    get #frames() { return frameList(this.#effect.getKeyframes()); }
    #finish() {
        if (this.#over) return;
        this.#over = true;
        this.#done[0](this);
        later(() => { if (this.#over) fire(this, 'finish', { currentTime: this.currentTime, timelineTime: now() }, G.AnimationPlaybackEvent); });
    }
    play() {
        let t = this.currentTime;
        if (t === null || this.#rate >= 0 && t >= this.#end) t = 0;
        if (this.#rate < 0 && (this.currentTime === null || t <= 0)) t = this.#end;
        this.#held = null;
        this.#start = now() - t / (this.#rate || 1);
        this.#go();
    }
    pause() { this.#held = this.currentTime || 0; this.#start = null; this.#go(); }
    finish() {
        if (this.#rate === 0 || this.#rate > 0 && this.#end === Infinity) fail('InvalidStateError', 'Cannot finish an animation without an end.');
        this.#held = this.#rate > 0 ? this.#end : 0;
        this.#start = now() - this.#held / this.#rate;
        this.#go();
    }
    reverse() { const t = this.currentTime; this.#rate = -this.#rate; if (t !== null) this.#held === null ? this.#start = now() - t / this.#rate : 0; this.#start = this.#start === null ? null : this.#start; this.play(); }
    cancel() {
        const was = this.playState;
        clearTimeout(this.#timer);
        this.#hide();
        this.#held = this.#start = null;
        if (was === 'idle') return;
        const no = this.#over ? null : this.#done[1];
        this.#renew();
        if (no) no(new DOMException('The user aborted a request.', 'AbortError'));
        later(() => fire(this, 'cancel', { timelineTime: now() }, G.AnimationPlaybackEvent));
    }
    persist() {}
    commitStyles() {
        const e = this.#effect, style = getComputedStyle(e.target);
        for (const f of e.getKeyframes()) for (const k of keys(f)) if (!notProperties.has(k)) e.target.style.setProperty(kebab(k), style.getPropertyValue(kebab(k)));
    }
}
onEvents(Animation.prototype, 'finish cancel remove');
/// Transitions and animations of stylesheets. Scripts can wait for their end.
class CSSAnimation extends Animation { get animationName() { return this.id; } }
class CSSTransition extends Animation { get transitionProperty() { return this.id; } }
function goingOn(root, deep) {
    const inside = (e) => e === root || deep && root.contains(e);
    const out = [...alive].filter((a) => a.playState !== 'finished' && inside(a.effect.target));
    const all = deep ? [root, ...root.querySelectorAll('*')] : [root];
    for (const e of all) {
        const list = e.nodeType === 1 ? $.goingOn(idOf(e)) : '';
        for (const line of list ? list.split('\n') : []) {
            const [name, left] = line.split(' ');
            const a = new (isKnown(name) ? CSSTransition : CSSAnimation)(new KeyframeEffect(null, null, { duration: +left === Infinity ? 1000 : max(0, +left), iterations: +left === Infinity ? Infinity : 1 }));
            a.id = name;
            a.play();
            a.effect.target = e;
            out.push(a);
        }
    }
    return out;
}

class Window extends EventTarget {}
onEvents(Window.prototype, everywhere + ' ' + [...forWindow].filter((n) => !everywhere.split(' ').includes(n)).join(' '));
setPrototypeOf(G, Window.prototype);
// Elements with an id can be used like variables, if nothing else has the name.
setPrototypeOf(Window.prototype, new Proxy(Object.create(EventTarget.prototype), {
    __proto__: null,
    has: (t, k) => k in t || typeof k === 'string' && ($.byId(0, k) >= 0 || $.frameNamed(k) >= 0),
    get(t, k, r) { return k in t || typeof k !== 'string' ? Reflect.get(t, k, r) : frameNamed(k) || wrap($.byId(0, k)) || undefined; },
}));
const getters = {
    innerWidth: () => $.view()[0], innerHeight: () => $.view()[1], outerWidth: () => $.view()[0], outerHeight: () => $.view()[1], devicePixelRatio: () => $.view()[2],
    scrollX: () => $.view()[3], scrollY: () => $.view()[4], pageXOffset: () => $.view()[3], pageYOffset: () => $.view()[4],
};
for (const k of keys(getters)) defineProperty(G, k, { get: getters[k], set(v) { defineProperty(G, k, { value: v, writable: true, configurable: true, enumerable: true }); }, enumerable: true, configurable: true });
for (const [k, v] of [['window', G], ['document', document]]) defineProperty(G, k, { value: v, enumerable: true });
defineProperty(G, 'location', { get: () => location, set(v) { location.href = v; }, enumerable: true });
const scrollWindow = (x, y) => { const v = $.view(), [a, b] = scrollArgs(x, y, [v[3], v[4]]); $.scroll(-1, a, b); };
assign(G, {
    self: G, frames: G, parent: above.length ? windowOf(above[0].window) : G, opener: null, frameElement: null, name: kin[1], closed: false, status: '', origin: kin[2], isSecureContext: location.protocol === 'https:', crossOriginIsolated: false,
    screenX: 0, screenY: 0, screenLeft: 0, screenTop: 0,
    history, navigator, screen, localStorage, sessionStorage, performance, console, customElements, crypto, CSS, visualViewport: assign(new EventTarget(), { get width() { return G.innerWidth; }, get height() { return G.innerHeight; }, scale: 1, offsetLeft: 0, offsetTop: 0, pageLeft: 0, pageTop: 0 }),
    setTimeout, clearTimeout, setInterval, clearInterval: clearTimeout, setImmediate: undefined, requestAnimationFrame, cancelAnimationFrame, requestIdleCallback, cancelIdleCallback, queueMicrotask,
    getComputedStyle, matchMedia, fetch, structuredClone, btoa, atob, reportError: report,
    getSelection() { return selected; },
    alert(m = '') { $.ask('alert', str(m)); }, confirm(m = '') { return $.ask('confirm', str(m)); }, prompt() { return null; }, print() {}, stop() {}, focus() {}, blur() {}, close() {}, moveTo() {}, moveBy() {}, resizeTo() {}, resizeBy() {}, find() { return false; },
    open(url) { if (gesture && url) { const u = $.url(str(url), $.base()); if (u) $.open(u[0]); } return null; },
    scroll: scrollWindow, scrollTo: scrollWindow, scrollBy(x, y) { const v = $.view(), [a, b] = scrollArgs(x, y, [0, 0]); $.scroll(-1, v[3] + a, v[4] + b); },
    postMessage(data, only, moved) {
        const loose = only !== null && typeof only === 'object', ports = portsOf(loose ? only : moved), copy = structuredClone(data);
        const who = readers(loose ? only.targetOrigin : only);
        if (who === null || who === '/' || who === kin[2]) later(() => fire(G, 'message', { data: copy, origin: kin[2], source: G, ports }, MessageEvent));
    },
});
defineProperty(G, 'top', { value: above.length ? windowOf(above[above.length - 1].window) : G, enumerable: true });
defineProperty(G, 'length', { get: () => $.frameCount(), set(v) { defineProperty(G, 'length', { value: v, writable: true, configurable: true, enumerable: true }); }, enumerable: true, configurable: true });
delete G.setImmediate;
Object.defineProperty(G, 'event', { get: () => undefined, set(v) { defineProperty(G, 'event', { value: v, writable: true, configurable: true }); }, configurable: true });
expose({
    DOMException, Event, EventTarget, Node, NodeList, HTMLCollection, RadioNodeList, HTMLFormControlsCollection, HTMLOptionsCollection, CharacterData, Text, Comment, CDATASection, ProcessingInstruction, DocumentType, DocumentFragment, ShadowRoot, Attr, NamedNodeMap, DOMTokenList, DOMStringMap, DOMRect, DOMRectReadOnly,
    ElementInternals, CustomStateSet, Element, HTMLElement, HTMLUnknownElement, SVGElement, SVGAnimatedString, SVGGraphicsElement, SVGSVGElement, SVGAElement, Image, Audio, TimeRanges, MediaError, MediaSource, SourceBuffer, SourceBufferList, MediaMetadata, Option, ValidityState, Document, HTMLDocument, DOMParser, XMLSerializer, NodeFilter, TreeWalker, NodeIterator, Range, Selection,
    Animation, KeyframeEffect, CSSAnimation, CSSTransition, DocumentTimeline, MutationObserver, MutationRecord, IntersectionObserver, IntersectionObserverEntry, ResizeObserver, ResizeObserverEntry, PerformanceObserver, CustomElementRegistry, CSSStyleDeclaration, CSSStyleSheet, CSSRule, CSSStyleRule, CSSRuleList, StyleSheetList,
    URL, URLSearchParams, Location, History, TextEncoder, TextDecoder, Blob, File, FileList, FileReader, DataTransfer, DataTransferItem, DataTransferItemList, FormData, Headers, ReadableStream, Request, Response, AbortSignal, AbortController, XMLHttpRequestEventTarget, XMLHttpRequestUpload, XMLHttpRequest, WebSocket,
    Storage, MediaQueryList, Screen, Navigator, Performance, MessagePort, MessageChannel, BroadcastChannel, Window,
});
for (const C of Reflect.ownKeys(G)) {
    const v = Object.getOwnPropertyDescriptor(G, C).value;
    if (typeof v === 'function' && typeof C === 'string' && /^[A-Z]/.test(C) && v.prototype && v.prototype instanceof Object && !Object.hasOwn(v.prototype, Symbol.toStringTag) && !/^(Object|Function|Array|String|Number|Boolean|Date|RegExp|.*Error|Proxy)$/.test(C)) defineProperty(v.prototype, Symbol.toStringTag, { value: C, configurable: true });
}
for (const [o, tag] of [[console, 'console'], [CSS, 'CSS'], [crypto, 'Crypto']]) defineProperty(o, Symbol.toStringTag, { value: tag, configurable: true });

// What the browser calls

let over = null, pressed = null;
const mouse = (type, target, m, more, C) => fire(target, type, { bubbles: true, cancelable: true, composed: true, clientX: m[0], clientY: m[1], screenX: m[0], screenY: m[1], button: m[2], buttons: m[3], detail: m[4], ctrlKey: m[5], shiftKey: m[6], altKey: m[7], ...more }, C || MouseEvent);
const pointer = { pointerId: 1, pointerType: 'mouse', isPrimary: true, detail: 0 };
const user = (f) => { gesture = touched = true; try { return f(); } finally { gesture = false; elsewhere = false; } };
shadows = $.hasShadows();
return {
    tick,
    next,
    report,
    refocus,
    moved(node, pseudoElement, kind, name, elapsedTime) {
        const e = wrap(node), one = kind.startsWith('transition');
        if (e && e.isConnected) fire(e, kind, { bubbles: true, cancelable: true, [one ? 'propertyName' : 'animationName']: name, elapsedTime, pseudoElement }, one ? G.TransitionEvent : G.AnimationEvent);
    },
    answered,
    letter(from, text, origin, port) {
        if (port === null) { const { data, ports } = unpack(text, from); return void fire(G, 'message', { data, ports, origin, source: windowOf(from) }, MessageEvent); }
        const to = farPorts.get(port);
        if (to) { const { data, ports } = unpack(text, from); takeFrom(to, data, ports); }
    },
    state(s) {
        ready = s;
        fire(document, 'readystatechange');
        if (s === 'interactive') return;
        fire(G, 'load', {}, null);
        fire(G, 'pageshow', { persisted: false }, G.PageTransitionEvent);
    },
    content() { fire(document, 'DOMContentLoaded', bubbling); },
    media(id, what, ...args) { const e = wrap(id); if (e instanceof HTMLMediaElement) tellMedia(e, what, args); },
    loaded(id, ok) { fire(wrap(id), ok ? 'load' : 'error'); },
    rejected(reason, promise) { if (fire(G, 'unhandledrejection', { cancelable: true, promise, reason }, PromiseRejectionEvent)) $.log('error', 'Uncaught (in promise) ' + $.describe(reason)[0]); },
    /// Says whether the page wants nothing else to happen.
    move(id, m) {
        const e = wrap(id), names = ['mousemove', 'mouseover', 'mouseout', 'mouseenter', 'mouseleave', 'pointermove', 'pointerover', 'pointerout', 'pointerenter', 'pointerleave'];
        const at = e && e.nodeType !== 1 ? e.parentElement : e;
        if (!names.some((n) => used.has(n))) return void (over = at);
        if (at !== over) {
            const old = over;
            over = at;
            // Also out of shadow trees and into them.
            const was = old && old.isConnected ? path(old, '', true) : [], is = at ? path(at, '', true) : [], shared = new Set(was);
            const into = is.filter((n) => n instanceof Element && !shared.has(n)).reverse(), here = new Set(is), leaving = was.filter((n) => n instanceof Element && !here.has(n));
            if (old && old.isConnected) {
                mouse('pointerout', old, m, { ...pointer, relatedTarget: at }, PointerEvent);
                mouse('mouseout', old, m, { relatedTarget: at });
                for (const n of leaving) mouse('pointerleave', n, m, { ...pointer, bubbles: false, composed: false, relatedTarget: at }, PointerEvent), mouse('mouseleave', n, m, { bubbles: false, composed: false, cancelable: false, relatedTarget: at });
            }
            if (at) {
                mouse('pointerover', at, m, { ...pointer, relatedTarget: old }, PointerEvent);
                mouse('mouseover', at, m, { relatedTarget: old });
                for (const n of into) mouse('pointerenter', n, m, { ...pointer, bubbles: false, composed: false, relatedTarget: old }, PointerEvent), mouse('mouseenter', n, m, { bubbles: false, composed: false, cancelable: false, relatedTarget: old });
            }
        }
        if (at) mouse('pointermove', at, m, pointer, PointerEvent), mouse('mousemove', at, m);
    },
    down(id, m) {
        const e = wrap(id);
        if (!e) return false;
        pressed = e;
        return user(() => {
            mouse('pointerdown', e, m, pointer, PointerEvent);
            // A button that opens and closes one does that itself when it is clicked.
            if (pops.length) { const by = e.closest && e.closest('[popovertarget]'); unpop(by && document.getElementById(by.getAttribute('popovertarget')) || e); }
            return !$.disabled(id) && !mouse('mousedown', e, m);
        });
    },
    up(id, m) {
        const e = wrap(id);
        if (!e) return;
        user(() => { mouse('pointerup', e, m, pointer, PointerEvent); mouse('mouseup', e, m); });
    },
    click(id, m, other) {
        const e = wrap(id);
        if (!e || $.disabled($.target(id)) && $.target(id) >= 0) return;
        user(() => {
            elsewhere = other;
            const before = trusted;
            trusted = true;
            const event = new PointerEvent(m[2] === 0 ? 'click' : 'auxclick', { bubbles: true, cancelable: true, composed: true, clientX: m[0], clientY: m[1], button: m[2], ctrlKey: m[5], shiftKey: m[6], altKey: m[7], ...pointer, detail: m[4] });
            trusted = before;
            press(e, event);
        });
    },
    mouse(type, id, m) { const e = wrap(id); return e ? !user(() => mouse(type, e, m)) : false; },
    wheel(id, m, dx, dy) { const e = wrap(id); return e && used.has('wheel') ? !mouse('wheel', e, m, { deltaX: dx, deltaY: dy }, WheelEvent) : false; },
    key(type, key, code, number, ctrl, shift, alt, repeat) {
        const e = wrap($.focus()) || document.activeElement || document.documentElement;
        if (pops.length && type === 'keydown' && key === 'Escape') { user(() => pop(pops[pops.length - 1], false)); return true; }
        return e ? !user(() => fire(e, type, { ...cancelable, composed: true, key, code, keyCode: number, which: number, charCode: type === 'keypress' ? number : 0, ctrlKey: ctrl, shiftKey: shift, altKey: alt, repeat }, KeyboardEvent)) : false;
    },
    press(id) { user(() => { const e = wrap(id); if (e) commit(focused), press(e, new PointerEvent('click', { bubbles: true, cancelable: true, composed: true })); }); },
    submit(id) { user(() => { commit(focused); submit(wrap(id), null); }); },
    typing(id, data, inputType) { return !fire(wrap(id), 'beforeinput', { ...cancelable, composed: true, data, inputType }, InputEvent); },
    typed(id, data, inputType) { fire(wrap(id), 'input', { bubbles: true, composed: true, data, inputType }, InputEvent); },
    unchosen(id) { fire(wrap(id), 'cancel', { bubbles: true }); },
    chosen(id) { const e = wrap(id); fire(e, 'input', { bubbles: true, composed: true }); fire(e, 'change', bubbling); },
    popped(json) { state = JSON.parse(json); fire(G, 'popstate', { state }, PopStateEvent); },
    hash(old) { fire(G, 'hashchange', { oldURL: old, newURL: location.href }, HashChangeEvent); },
    leave() { fire(G, 'pagehide', {}, G.PageTransitionEvent); fire(G, 'unload'); },
};
})
