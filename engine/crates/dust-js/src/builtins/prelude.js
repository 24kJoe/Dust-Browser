// What is built in but does not need Rust. Pages may change all objects they can reach, so
// nothing here relies on methods of them.
(function ($) {
'use strict';
const { add, bare, put, isCallable, isConstructor, isTyped, length, species } = $;
const { floor, min, max, abs, trunc, round } = Math;
const { create, defineProperty } = Object;
const isArray = Array.isArray;
const defaultThen = Promise.prototype.then;
const ArrayBase = Array;

function needFunction(f) {
    if (!isCallable(f)) throw new TypeError((typeof f === 'object' ? 'object' : String(f)) + ' is not a function');
}
function whole(v) {
    v = +v;
    return v !== v ? 0 : trunc(v);
}
function place(v, len, usual) {
    if (v === undefined) return usual;
    v = whole(v);
    return v < 0 ? max(len + v, 0) : min(v, len);
}
function objectOf(v) {
    if (v == null) throw new TypeError('Array.prototype method called on null or undefined');
    return Object(v);
}

// Arrays. The first group also serves typed arrays.
const both = {
    forEach(f, t = undefined) {
        const o = objectOf(this), len = length(o);
        needFunction(f);
        for (let i = 0; i < len; i++) if (i in o) f.call(t, o[i], i, o);
    },
    some(f, t = undefined) {
        const o = objectOf(this), len = length(o);
        needFunction(f);
        for (let i = 0; i < len; i++) if (i in o && f.call(t, o[i], i, o)) return true;
        return false;
    },
    every(f, t = undefined) {
        const o = objectOf(this), len = length(o);
        needFunction(f);
        for (let i = 0; i < len; i++) if (i in o && !f.call(t, o[i], i, o)) return false;
        return true;
    },
    find(f, t = undefined) {
        const o = objectOf(this), len = length(o);
        needFunction(f);
        for (let i = 0; i < len; i++) {
            const v = o[i];
            if (f.call(t, v, i, o)) return v;
        }
    },
    findIndex(f, t = undefined) {
        const o = objectOf(this), len = length(o);
        needFunction(f);
        for (let i = 0; i < len; i++) if (f.call(t, o[i], i, o)) return i;
        return -1;
    },
    findLast(f, t = undefined) {
        const o = objectOf(this);
        needFunction(f);
        for (let i = length(o) - 1; i >= 0; i--) {
            const v = o[i];
            if (f.call(t, v, i, o)) return v;
        }
    },
    findLastIndex(f, t = undefined) {
        const o = objectOf(this);
        needFunction(f);
        for (let i = length(o) - 1; i >= 0; i--) if (f.call(t, o[i], i, o)) return i;
        return -1;
    },
    reduce(f, start = undefined) {
        const o = objectOf(this), len = length(o);
        needFunction(f);
        let i = 0, v = start;
        if (arguments.length < 2) {
            while (i < len && !(i in o)) i++;
            if (i >= len) throw new TypeError('Reduce of empty array with no initial value');
            v = o[i++];
        }
        for (; i < len; i++) if (i in o) v = f(v, o[i], i, o);
        return v;
    },
    reduceRight(f, start = undefined) {
        const o = objectOf(this);
        needFunction(f);
        let i = length(o) - 1, v = start;
        if (arguments.length < 2) {
            while (i >= 0 && !(i in o)) i--;
            if (i < 0) throw new TypeError('Reduce of empty array with no initial value');
            v = o[i--];
        }
        for (; i >= 0; i--) if (i in o) v = f(v, o[i], i, o);
        return v;
    },
    at(i) {
        const o = objectOf(this), len = length(o);
        i = whole(i);
        return o[i < 0 ? len + i : i];
    },
    copyWithin(to, from, end = undefined) {
        const o = objectOf(this), len = length(o);
        to = place(to, len, 0);
        from = place(from, len, 0);
        let count = min(place(end, len, len) - from, len - to), step = 1;
        if (from < to && to < from + count) {
            step = -1;
            from += count - 1;
            to += count - 1;
        }
        for (; count > 0; count--, from += step, to += step) if (from in o) o[to] = o[from]; else delete o[to];
        return o;
    },
};

function* pairs(o) {
    for (let i = 0; i < length(o); i++) yield [i, o[i]];
}
const arrays = {
    map(f, t = undefined) {
        const o = objectOf(this), len = length(o);
        needFunction(f);
        const out = species(o, len);
        for (let i = 0; i < len; i++) if (i in o) put(out, i, f.call(t, o[i], i, o));
        if (out.length !== len) out.length = len;
        return out;
    },
    filter(f, t = undefined) {
        const o = objectOf(this), len = length(o);
        needFunction(f);
        const out = species(o, 0);
        let count = 0;
        for (let i = 0; i < len; i++) if (i in o) {
            const v = o[i];
            if (f.call(t, v, i, o)) put(out, count++, v);
        }
        return out;
    },
    flat(depth) {
        const o = objectOf(this);
        const out = species(o, 0);
        flatten(out, o, depth === undefined ? 1 : whole(depth), 0);
        return out;
    },
    flatMap(f, t = undefined) {
        const o = objectOf(this), len = length(o);
        needFunction(f);
        const out = species(o, 0);
        let count = 0;
        for (let i = 0; i < len; i++) if (i in o) {
            const v = f.call(t, o[i], i, o);
            if (isArray(v)) count = flatten(out, v, 0, count); else put(out, count++, v);
        }
        return out;
    },
    toReversed() {
        const o = objectOf(this), len = length(o), out = new ArrayBase(len);
        for (let i = 0; i < len; i++) out[i] = o[len - 1 - i];
        return out;
    },
    toSorted(f) {
        if (f !== undefined) needFunction(f);
        const o = objectOf(this), len = length(o), out = new ArrayBase(len);
        for (let i = 0; i < len; i++) out[i] = o[i];
        return sort.call(out, f);
    },
    toSpliced(start, count, ...items) {
        const o = objectOf(this), len = length(o), out = [];
        start = place(start, len, 0);
        count = arguments.length === 0 ? 0 : arguments.length === 1 ? len - start : min(max(whole(count), 0), len - start);
        let n = 0;
        for (let i = 0; i < start; i++) out[n++] = o[i];
        for (let i = 0; i < items.length; i++) out[n++] = items[i];
        for (let i = start + count; i < len; i++) out[n++] = o[i];
        return out;
    },
    with(i, v) {
        const o = objectOf(this), len = length(o), out = new ArrayBase(len);
        i = whole(i);
        if (i < 0) i += len;
        if (i < 0 || i >= len) throw new RangeError('Invalid index : ' + i);
        for (let k = 0; k < len; k++) out[k] = k === i ? v : o[k];
        return out;
    },
    toLocaleString() {
        const o = objectOf(this), len = length(o);
        let out = '';
        for (let i = 0; i < len; i++) out += (i ? ',' : '') + (o[i] == null ? '' : o[i].toLocaleString());
        return out;
    },
    entries() {
        return pairs(objectOf(this));
    },
};
function flatten(out, o, depth, count) {
    const len = length(o);
    for (let i = 0; i < len; i++) if (i in o) {
        const v = o[i];
        if (depth > 0 && isArray(v)) count = flatten(out, v, depth - 1, count); else put(out, count++, v);
    }
    return count;
}
const { sort, join, reverse, indexOf, lastIndexOf, includes } = Array.prototype;
add(Array.prototype, both);
add(Array.prototype, arrays);
Array.prototype[Symbol.unscopables] = undefined;
defineProperty(Array.prototype, Symbol.unscopables, { __proto__: null, writable: false, enumerable: false, value: {
    __proto__: null, at: true, copyWithin: true, entries: true, fill: true, find: true, findIndex: true, findLast: true, findLastIndex: true, flat: true,
    flatMap: true, includes: true, keys: true, toReversed: true, toSorted: true, toSpliced: true, values: true,
} });
add(Array, {
    from(source, f = undefined, t = undefined) {
        const make = isConstructor(this) ? this : ArrayBase;
        if (f !== undefined) needFunction(f);
        if (source == null) throw new TypeError(source + ' is not iterable');
        let i = 0;
        if (source[Symbol.iterator] != null) {
            const out = new make();
            for (const v of source) put(out, i, f ? f.call(t, v, i) : v), i++;
            out.length = i;
            return out;
        }
        const o = Object(source), len = length(o), out = new make(len);
        for (; i < len; i++) put(out, i, f ? f.call(t, o[i], i) : o[i]);
        out.length = len;
        return out;
    },
    of(...items) {
        const make = isConstructor(this) ? this : ArrayBase, len = items.length, out = new make(len);
        for (let i = 0; i < len; i++) put(out, i, items[i]);
        out.length = len;
        return out;
    },
    async fromAsync(source, f, t) {
        const out = [];
        let i = 0;
        if (source[Symbol.asyncIterator] == null && source[Symbol.iterator] == null) source = ArrayBase.from(source);
        for await (const v of source) out[i] = f ? await f.call(t, v, i) : v, i++;
        return out;
    },
});

// Typed arrays
function typed(v) {
    if (!isTyped(v)) throw new TypeError('this is not a typed array.');
    return v;
}
function sameKind(o, what) {
    const c = o.constructor;
    return new (c && c[Symbol.species] || c)(what);
}
add($.typed, both);
add($.typed, {
    map(f, t = undefined) {
        typed(this);
        needFunction(f);
        const len = this.length, out = sameKind(this, len);
        for (let i = 0; i < len; i++) out[i] = f.call(t, this[i], i, this);
        return out;
    },
    filter(f, t = undefined) {
        typed(this);
        needFunction(f);
        const kept = [];
        let count = 0;
        for (let i = 0; i < this.length; i++) if (f.call(t, this[i], i, this)) kept[count++] = this[i];
        return sameKind(this, kept);
    },
    sort(f) {
        typed(this);
        const list = [];
        for (let i = 0; i < this.length; i++) list[i] = this[i];
        sort.call(list, f || ((a, b) => a < b ? -1 : a > b ? 1 : 0));
        for (let i = 0; i < list.length; i++) this[i] = list[i];
        return this;
    },
    toSorted(f) {
        return sameKind(typed(this), this).sort(f);
    },
    toReversed() {
        return sameKind(typed(this), this).reverse();
    },
    with(i, v) {
        const out = sameKind(typed(this), this);
        i = whole(i);
        if (i < 0) i += this.length;
        if (i < 0 || i >= this.length) throw new RangeError('Invalid typed array index');
        out[i] = v;
        return out;
    },
    join(separator) { return join.call(typed(this), separator); },
    reverse() { return reverse.call(typed(this)); },
    indexOf(v, from) { return indexOf.call(typed(this), v, from); },
    includes(v, from) { return includes.call(typed(this), v, from); },
    lastIndexOf(v, ...from) { return lastIndexOf.call(typed(this), v, ...from); },
    toString() { return join.call(typed(this)); },
    toLocaleString: arrays.toLocaleString,
    keys: Array.prototype.keys,
    entries: arrays.entries,
});
add(Object.getPrototypeOf(Int8Array), {
    from(source, f, t) {
        const list = ArrayBase.from(source, f, t);
        return new this(list);
    },
    of(...items) {
        return new this(items);
    },
});

// Objects, maps and sets
add(Object, {
    fromEntries(source) {
        const out = {};
        for (const pair of source) put(out, pair[0], pair[1]);
        return out;
    },
    groupBy(source, f) {
        const out = bare();
        let i = 0;
        for (const v of source) {
            const k = f(v, i++);
            const key = typeof k === 'symbol' ? k : `${k}`;
            const list = out[key] || (out[key] = []);
            list[list.length] = v;
        }
        return out;
    },
});
add(Map, {
    groupBy(source, f) {
        const out = new Map();
        let i = 0;
        for (const v of source) {
            const k = f(v, i++), list = out.get(k);
            if (list) list[list.length] = v; else out.set(k, [v]);
        }
        return out;
    },
});
function setLike(v) {
    if (v === null || typeof v !== 'object' && typeof v !== 'function') throw new TypeError('The argument is not a set');
    const size = +v.size;
    if (size !== size) throw new TypeError("The 'size' property is not a number");
    needFunction(v.has);
    needFunction(v.keys);
    return v;
}
function* keysOf(set) {
    const it = set.keys();
    for (let r = it.next(); !r.done; r = it.next()) yield r.value;
}
add(Set.prototype, {
    union(other) {
        const out = new Set(this);
        for (const v of keysOf(setLike(other))) out.add(v);
        return out;
    },
    intersection(other) {
        setLike(other);
        const out = new Set();
        for (const v of this) if (other.has(v)) out.add(v);
        return out;
    },
    difference(other) {
        setLike(other);
        const out = new Set();
        for (const v of this) if (!other.has(v)) out.add(v);
        return out;
    },
    symmetricDifference(other) {
        const out = new Set(this);
        for (const v of keysOf(setLike(other))) if (this.has(v)) out.delete(v); else out.add(v);
        return out;
    },
    isSubsetOf(other) {
        setLike(other);
        for (const v of this) if (!other.has(v)) return false;
        return true;
    },
    isSupersetOf(other) {
        for (const v of keysOf(setLike(other))) if (!this.has(v)) return false;
        return true;
    },
    isDisjointFrom(other) {
        setLike(other);
        for (const v of this) if (other.has(v)) return false;
        return true;
    },
});

// Iterators
function direct(it) {
    if (it === null || typeof it !== 'object' && typeof it !== 'function') throw new TypeError('Iterator helper called on non-object');
    return { __proto__: null, it, next: it.next };
}
function* walk(source) {
    const { it, next } = source;
    let done = false;
    try {
        while (true) {
            const r = next.call(it);
            if (r === null || typeof r !== 'object') throw new TypeError('Iterator result ' + String(r) + ' is not an object');
            if (r.done) {
                done = true;
                return;
            }
            yield r.value;
        }
    } catch (e) {
        done = true;
        throw e;
    } finally {
        if (!done && it.return !== undefined) it.return();
    }
}
function count(v) {
    v = +v;
    if (v !== v) throw new RangeError('The argument must be a number');
    v = whole(v);
    if (v < 0) throw new RangeError(v + ' must be positive');
    return v;
}
const helpers = {
    *map(source, f) {
        let i = 0;
        for (const v of walk(source)) yield f(v, i++);
    },
    *filter(source, f) {
        let i = 0;
        for (const v of walk(source)) if (f(v, i++)) yield v;
    },
    *take(source, n) {
        if (n <= 0) {
            if (source.it.return !== undefined) source.it.return();
            return;
        }
        for (const v of walk(source)) {
            yield v;
            if (--n <= 0) return;
        }
    },
    *drop(source, n) {
        for (const v of walk(source)) if (n > 0) n--; else yield v;
    },
    *flatMap(source, f) {
        let i = 0;
        for (const v of walk(source)) {
            const inner = f(v, i++);
            if (typeof inner === 'string') throw new TypeError('The result is not iterable');
            yield* inner;
        }
    },
};
function Iterator() {
    if (new.target === undefined || new.target === Iterator) throw new TypeError('Abstract class Iterator not directly constructable');
}
defineProperty(Iterator, 'prototype', { __proto__: null, value: $.iterator, writable: false });
add($.iterator, {
    constructor: Iterator,
    map(f) { needFunction(f); return helpers.map(direct(this), f); },
    filter(f) { needFunction(f); return helpers.filter(direct(this), f); },
    take(n) { return helpers.take(direct(this), count(n)); },
    drop(n) { return helpers.drop(direct(this), count(n)); },
    flatMap(f) { needFunction(f); return helpers.flatMap(direct(this), f); },
    reduce(f, ...start) {
        needFunction(f);
        let any = start.length > 0, v = start[0], i = 0;
        for (const x of walk(direct(this))) {
            v = any ? f(v, x, i) : x;
            any = true;
            i++;
        }
        if (!any) throw new TypeError('Reduce of a done iterator with no initial value');
        return v;
    },
    toArray() {
        const out = [];
        for (const v of walk(direct(this))) out[out.length] = v;
        return out;
    },
    forEach(f) {
        needFunction(f);
        let i = 0;
        for (const v of walk(direct(this))) f(v, i++);
    },
    some(f) {
        needFunction(f);
        let i = 0;
        for (const v of walk(direct(this))) if (f(v, i++)) return true;
        return false;
    },
    every(f) {
        needFunction(f);
        let i = 0;
        for (const v of walk(direct(this))) if (!f(v, i++)) return false;
        return true;
    },
    find(f) {
        needFunction(f);
        let i = 0;
        for (const v of walk(direct(this))) if (f(v, i++)) return v;
    },
    [Symbol.toStringTag]: 'Iterator',
});
add(Iterator, {
    from(source) {
        const f = source[Symbol.iterator];
        const it = f == null ? source : f.call(source);
        return it instanceof Iterator ? it : walk(direct(it));
    },
});

// Promises
function each(C, source, step, finish) {
    return new C((resolve, reject) => {
        const take = C.resolve;
        needFunction(take);
        let left = 1, i = 0;
        const values = [];
        const done = () => { if (--left === 0) finish(values, resolve, reject); };
        for (const v of source) {
            const at = i++;
            let called = false;
            const once = (value) => {
                if (called) return;
                called = true;
                values[at] = value;
                done();
            };
            values[at] = undefined;
            left++;
            step(take.call(C, v), once, resolve, reject);
        }
        done();
    });
}
add(Promise, {
    all(source) {
        return each(this, source, (p, once, resolve, reject) => p.then(once, reject), (values, resolve) => resolve(values));
    },
    allSettled(source) {
        return each(this, source, (p, once) => p.then((value) => once({ status: 'fulfilled', value }), (reason) => once({ status: 'rejected', reason })), (values, resolve) => resolve(values));
    },
    any(source) {
        return each(this, source, (p, once, resolve) => p.then(resolve, once), (errors, resolve, reject) => reject(new AggregateError(errors, 'All promises were rejected')));
    },
    race(source) {
        return new this((resolve, reject) => {
            for (const v of source) this.resolve(v).then(resolve, reject);
        });
    },
    try(f, ...args) {
        return new this((resolve) => resolve(f(...args)));
    },
});
add(Promise.prototype, {
    catch(f) {
        return this.then(undefined, f);
    },
    finally(f) {
        if (!isCallable(f)) return this.then(f, f);
        let C = this.constructor;
        C = C && C[Symbol.species] || Promise;
        return this.then((v) => C.resolve(f()).then(() => v), (e) => C.resolve(f()).then(() => { throw e; }));
    },
});

// Nothing is ever told, which is allowed.
class FinalizationRegistry {
    constructor(f) { needFunction(f); }
    register() {}
    unregister() { return false; }
}

// Words for numbers and dates, in English whatever is asked for.
const months = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
const days = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
const symbols = { __proto__: null, USD: '$', EUR: '€', GBP: '£', JPY: '¥', INR: '₹', CNY: 'CN¥', KRW: '₩', BRL: 'R$', CAD: 'CA$', AUD: 'A$', MXN: 'MX$', ILS: '₪', VND: '₫', NZD: 'NZ$', HKD: 'HK$', TWD: 'NT$' };
const { toFixed } = Number.prototype;
const locale = (l) => typeof l === 'string' ? l : isArray(l) && l.length ? String(l[0]) : l && l.baseName || $.language();
const two = (v) => v < 10 ? '0' + v : '' + v;

function group(text) {
    let out = '';
    for (let i = 0; i < text.length; i++) {
        if (i && (text.length - i) % 3 === 0) out += ',';
        out += text[i];
    }
    return out;
}
class NumberFormat {
    #o; #l; #f;
    constructor(l, o) {
        o = Object(o);
        this.#l = locale(l);
        const style = o.style === undefined ? 'decimal' : String(o.style);
        const currency = o.currency === undefined ? undefined : String(o.currency).toUpperCase();
        if (style === 'currency' && currency === undefined) throw new TypeError('Currency code is required with currency style.');
        const places = style === 'currency' ? currency === 'JPY' || currency === 'KRW' || currency === 'VND' ? 0 : 2 : 0;
        const compact = o.notation === 'compact';
        const least = o.minimumFractionDigits === undefined ? min(places, o.maximumFractionDigits === undefined ? 100 : +o.maximumFractionDigits) : +o.minimumFractionDigits;
        const most = o.maximumFractionDigits === undefined ? max(least, style === 'currency' ? places : style === 'percent' || compact ? 0 : 3) : +o.maximumFractionDigits;
        if (!(least >= 0 && most <= 100 && least <= most)) throw new RangeError('maximumFractionDigits value is out of range.');
        this.#o = {
            style, currency, currencyDisplay: o.currencyDisplay || 'symbol', unit: o.unit, unitDisplay: o.unitDisplay || 'short', notation: o.notation || 'standard',
            compactDisplay: o.compactDisplay || 'short', signDisplay: o.signDisplay || 'auto', useGrouping: o.useGrouping === undefined ? true : o.useGrouping,
            minimumIntegerDigits: o.minimumIntegerDigits === undefined ? 1 : +o.minimumIntegerDigits, minimumFractionDigits: least, maximumFractionDigits: most,
            minimumSignificantDigits: o.minimumSignificantDigits, maximumSignificantDigits: o.maximumSignificantDigits, plain: o.maximumFractionDigits === undefined && o.maximumSignificantDigits === undefined,
        };
    }
    #number(v) {
        const o = this.#o;
        if (typeof v === 'bigint') return o.useGrouping ? group(`${v}`) : `${v}`;
        if (v !== v) return 'NaN';
        if (v === Infinity) return '∞';
        let end = '';
        let places = o.maximumFractionDigits;
        if (o.notation === 'compact') {
            const steps = o.compactDisplay === 'long' ? [' trillion', ' billion', ' million', ' thousand'] : ['T', 'B', 'M', 'K'];
            for (let i = 0, size = 1e12; i < 4; i++, size /= 1e3) if (v >= size * 0.9995) {
                v /= size;
                end = steps[i];
                break;
            }
            if (o.plain) places = v < 9.95 ? 1 : 0;
        }
        let text;
        if (o.maximumSignificantDigits !== undefined || o.minimumSignificantDigits !== undefined) {
            text = `${+Number.prototype.toPrecision.call(v, o.maximumSignificantDigits === undefined ? 21 : +o.maximumSignificantDigits)}`;
        } else if (v >= 1e21) {
            text = BigInt(v).toString();
        } else {
            text = toFixed.call(v, places);
            if (places > o.minimumFractionDigits) {
                let to = text.length;
                const least = to - (places - o.minimumFractionDigits);
                while (to > least && text[to - 1] === '0') to--;
                if (text[to - 1] === '.') to--;
                text = text.slice(0, to);
            }
        }
        const dot = text.indexOf('.');
        let front = dot < 0 ? text : text.slice(0, dot);
        while (front.length < o.minimumIntegerDigits) front = '0' + front;
        return (o.useGrouping && !(o.notation === 'compact' && front.length < 5) ? group(front) : front) + (dot < 0 ? '' : text.slice(dot)) + end;
    }
    #text(v) {
        const o = this.#o;
        v = typeof v === 'bigint' ? v : +v;
        const negative = v < 0 || Object.is(v, -0);
        if (negative) v = -v;
        let text = this.#number(o.style === 'percent' ? Number(v) * 100 : v);
        if (o.style === 'percent') text += '%';
        else if (o.style === 'currency') {
            text = o.currencyDisplay === 'code' ? o.currency + ' ' + text : o.currencyDisplay === 'name' ? text + ' ' + o.currency : (symbols[o.currency] || o.currency + ' ') + text;
        } else if (o.style === 'unit') text += o.unitDisplay === 'long' ? ' ' + o.unit + (v === 1 ? '' : 's') : ' ' + ({ kilometer: 'km', meter: 'm', kilogram: 'kg', gram: 'g', byte: 'byte', kilobyte: 'kB', megabyte: 'MB', gigabyte: 'GB', celsius: '°C', hour: 'hr', minute: 'min', second: 'sec', day: v === 1 ? 'day' : 'days', liter: 'L', percent: '%' }[o.unit] || o.unit);
        const sign = o.signDisplay;
        if (negative && sign !== 'never' && !(v == 0 && sign !== 'always')) return '-' + text;
        return sign === 'always' || sign === 'exceptZero' && v != 0 ? '+' + text : text;
    }
    get format() {
        return this.#f || (this.#f = (v) => this.#text(v));
    }
    formatToParts(v) {
        const parts = [], text = this.#text(v);
        let type = '', value = '', fraction = false;
        for (const c of text) {
            const t = c >= '0' && c <= '9' ? fraction ? 'fraction' : 'integer' : c === '.' ? 'decimal' : c === ',' ? 'group' : c === '-' ? 'minusSign' : c === '+' ? 'plusSign' : c === '%' ? 'percentSign' : c === ' ' ? 'literal' : this.#o.style === 'currency' ? 'currency' : 'unit';
            if (t === 'decimal') fraction = true;
            if (t !== type && type) parts[parts.length] = { type, value }, value = '';
            type = t;
            value += c;
        }
        parts[parts.length] = { type, value };
        return parts;
    }
    formatRange(a, b) { return this.#text(a) + '–' + this.#text(b); }
    resolvedOptions() {
        const { plain, ...o } = this.#o;
        return { locale: this.#l, numberingSystem: 'latn', ...o };
    }
}
const widths = ['weekday', 'era', 'year', 'month', 'day', 'dayPeriod', 'hour', 'minute', 'second', 'fractionalSecondDigits'];
class DateTimeFormat {
    #o; #l; #f;
    constructor(l, o, usual) {
        o = Object(o);
        this.#l = locale(l);
        const r = { timeZone: o.timeZone === undefined ? $.timeZone() : String(o.timeZone) };
        let date = false, time = false;
        for (let i = 0; i < widths.length; i++) if (o[widths[i]] !== undefined) {
            r[widths[i]] = o[widths[i]];
            if (i < 5) date = true; else time = true;
        }
        if (o.dateStyle !== undefined) {
            const s = r.dateStyle = o.dateStyle;
            r.year = s === 'short' ? '2-digit' : 'numeric';
            r.month = s === 'short' ? 'numeric' : s === 'medium' ? 'short' : 'long';
            r.day = 'numeric';
            if (s === 'full') r.weekday = 'long';
            date = true;
        }
        if (o.timeStyle !== undefined) {
            const s = r.timeStyle = o.timeStyle;
            r.hour = 'numeric';
            r.minute = '2-digit';
            if (s !== 'short') r.second = '2-digit';
            if (s === 'full' || s === 'long') r.timeZoneName = 'short';
            time = true;
        }
        if (o.timeZoneName !== undefined) r.timeZoneName = o.timeZoneName;
        if (!date && (usual === 'date' || usual === 'all' || !time && usual === undefined)) r.year = r.month = r.day = 'numeric';
        if (!time && (usual === 'time' || usual === 'all')) r.hour = 'numeric', r.minute = r.second = '2-digit';
        r.hour12 = o.hour12 !== undefined ? !!o.hour12 : o.hourCycle !== undefined ? o.hourCycle === 'h12' || o.hourCycle === 'h11' : true;
        this.#o = r;
    }
    #parts(v) {
        const o = this.#o, d = v === undefined ? new Date() : new Date(v);
        if (d.getTime() !== d.getTime()) throw new RangeError('Invalid time value');
        const zone = o.timeZone, utc = zone === 'UTC' || zone === 'GMT' || zone === 'Etc/UTC';
        const get = (name) => utc ? d['getUTC' + name]() : d['get' + name]();
        const parts = [];
        const push = (type, value) => { parts[parts.length] = { type, value: `${value}` }; };
        const glue = (value) => { if (parts.length) push('literal', value); };
        const words = o.month !== undefined && o.month !== 'numeric' && o.month !== '2-digit';
        if (o.weekday !== undefined) push('weekday', o.weekday === 'long' ? days[get('Day')] : days[get('Day')].slice(0, o.weekday === 'narrow' ? 1 : 3));
        const day = o.day === '2-digit' ? two(get('Date')) : get('Date');
        const year = o.year === '2-digit' ? two(get('FullYear') % 100) : get('FullYear');
        if (words) {
            if (o.month) glue(', '), push('month', o.month === 'long' ? months[get('Month')] : months[get('Month')].slice(0, o.month === 'narrow' ? 1 : 3));
            if (o.day) push('literal', ' '), push('day', day);
            if (o.year) push('literal', o.day ? ', ' : ' '), push('year', year);
        } else {
            if (o.month) glue(', '), push('month', o.month === '2-digit' ? two(get('Month') + 1) : get('Month') + 1);
            if (o.day) glue(o.month ? '/' : ', '), push('day', day);
            if (o.year) glue(o.month || o.day ? '/' : ', '), push('year', year);
        }
        if (o.hour !== undefined || o.minute !== undefined || o.second !== undefined) {
            glue(o.dateStyle === 'long' || o.dateStyle === 'full' ? ' at ' : ', ');
            const h = get('Hours');
            let first = true;
            if (o.hour !== undefined) {
                const shown = o.hour12 ? h % 12 || 12 : h;
                push('hour', o.hour === '2-digit' || !o.hour12 ? two(shown) : shown);
                first = false;
            }
            if (o.minute !== undefined) {
                if (!first) push('literal', ':');
                push('minute', first && o.minute !== '2-digit' ? get('Minutes') : two(get('Minutes')));
                first = false;
            }
            if (o.second !== undefined) {
                if (!first) push('literal', ':');
                push('second', first && o.second !== '2-digit' ? get('Seconds') : two(get('Seconds')));
            }
            if (o.fractionalSecondDigits) push('literal', '.'), push('fractionalSecond', `${1000 + get('Milliseconds')}`.slice(1, 1 + o.fractionalSecondDigits));
            if (o.hour !== undefined && o.hour12) push('literal', ' '), push('dayPeriod', h < 12 ? 'AM' : 'PM');
        }
        if (o.timeZoneName !== undefined) {
            const ahead = utc ? 0 : -d.getTimezoneOffset(), a = abs(ahead);
            push('literal', ' ');
            push('timeZoneName', utc ? 'UTC' : 'GMT' + (ahead ? (ahead < 0 ? '-' : '+') + floor(a / 60) + (a % 60 ? ':' + two(a % 60) : '') : ''));
        }
        return parts;
    }
    #text(v) {
        let out = '';
        const parts = this.#parts(v);
        for (let i = 0; i < parts.length; i++) out += parts[i].value;
        return out;
    }
    get format() {
        return this.#f || (this.#f = (v) => this.#text(v));
    }
    formatToParts(v) { return this.#parts(v); }
    formatRange(a, b) { return this.#text(a) + ' – ' + this.#text(b); }
    resolvedOptions() {
        return { locale: this.#l, calendar: 'gregory', numberingSystem: 'latn', ...this.#o };
    }
}
const compare = String.prototype.localeCompare;
class Collator {
    #o; #l;
    constructor(l, o) {
        o = Object(o);
        this.#l = locale(l);
        this.#o = { usage: o.usage || 'sort', sensitivity: o.sensitivity || 'variant', ignorePunctuation: false, collation: 'default', numeric: !!o.numeric, caseFirst: 'false' };
        this.compare = (a, b) => {
            a = `${a}`;
            b = `${b}`;
            const s = this.#o.sensitivity;
            if (s === 'base' || s === 'case') a = a.normalize('NFD').replace(/[\u0300-\u036f]/g, ''), b = b.normalize('NFD').replace(/[\u0300-\u036f]/g, '');
            if (s === 'base' || s === 'accent') a = a.toLowerCase(), b = b.toLowerCase();
            if (this.#o.numeric) {
                const x = a.match(/\d+|\D+/g) || [], y = b.match(/\d+|\D+/g) || [];
                for (let i = 0; i < x.length && i < y.length; i++) {
                    const c = /^\d/.test(x[i]) && /^\d/.test(y[i]) ? x[i] - y[i] : compare.call(x[i], y[i]);
                    if (c) return c < 0 ? -1 : 1;
                }
                return x.length - y.length;
            }
            return compare.call(a, b);
        };
    }
    resolvedOptions() { return { locale: this.#l, ...this.#o }; }
}
class PluralRules {
    #o; #l;
    constructor(l, o) {
        this.#l = locale(l);
        this.#o = Object(o);
    }
    select(v) {
        v = +v;
        if (this.#o.type === 'ordinal') {
            const a = v % 10, b = v % 100;
            return a === 1 && b !== 11 ? 'one' : a === 2 && b !== 12 ? 'two' : a === 3 && b !== 13 ? 'few' : 'other';
        }
        return v === 1 ? 'one' : 'other';
    }
    resolvedOptions() { return { locale: this.#l, type: this.#o.type || 'cardinal', pluralCategories: ['one', 'other'] }; }
}
class RelativeTimeFormat {
    #o; #l;
    constructor(l, o) {
        this.#l = locale(l);
        this.#o = Object(o);
    }
    format(v, unit) {
        v = +v;
        unit = `${unit}`;
        if (unit[unit.length - 1] === 's') unit = unit.slice(0, -1);
        if (this.#o.numeric === 'auto') {
            if (unit === 'day' && abs(v) <= 1) return v === 0 ? 'today' : v < 0 ? 'yesterday' : 'tomorrow';
            if (v === 0) return unit === 'second' ? 'now' : 'this ' + unit;
            if (abs(v) === 1 && unit !== 'second' && unit !== 'minute' && unit !== 'hour') return (v < 0 ? 'last ' : 'next ') + unit;
        }
        const a = abs(v), text = `${new NumberFormat().format(a)} ${unit}${a === 1 ? '' : 's'}`;
        return v < 0 || Object.is(v, -0) ? text + ' ago' : 'in ' + text;
    }
    formatToParts(v, unit) { return [{ type: 'literal', value: this.format(v, unit) }]; }
    resolvedOptions() { return { locale: this.#l, style: this.#o.style || 'long', numeric: this.#o.numeric || 'always', numberingSystem: 'latn' }; }
}
class ListFormat {
    #o; #l;
    constructor(l, o) {
        this.#l = locale(l);
        this.#o = Object(o);
    }
    format(list) {
        const all = [...list], word = this.#o.type === 'disjunction' ? 'or' : 'and', last = all.length - 1;
        if (all.length < 2) return all.length ? all[0] : '';
        if (all.length === 2) return `${all[0]} ${word} ${all[1]}`;
        let out = '';
        for (let i = 0; i < last; i++) out += all[i] + ', ';
        return out + word + ' ' + all[last];
    }
    resolvedOptions() { return { locale: this.#l, type: this.#o.type || 'conjunction', style: this.#o.style || 'long' }; }
}
class DisplayNames {
    #l; #o;
    constructor(l, o) {
        this.#l = locale(l);
        this.#o = Object(o);
    }
    of(code) { return `${code}`; }
    resolvedOptions() { return { locale: this.#l, type: this.#o.type, style: 'long', fallback: 'code' }; }
}
class Locale {
    constructor(tag) {
        const parts = `${tag}`.split('-');
        this.baseName = `${tag}`;
        this.language = parts[0].toLowerCase();
        for (let i = 1; i < parts.length; i++) if (parts[i].length === 2) this.region = parts[i].toUpperCase(); else if (parts[i].length === 4) this.script = parts[i];
    }
    toString() { return this.baseName; }
}
class Segmenter {
    #o; #l;
    constructor(l, o) {
        this.#l = locale(l);
        this.#o = Object(o);
    }
    segment(input) {
        input = `${input}`;
        const granularity = this.#o.granularity || 'grapheme';
        return {
            *[Symbol.iterator]() {
                const by = granularity === 'word' ? /[\p{L}\p{N}_']+|\s+|[^]/gu : granularity === 'sentence' ? /[^.!?]+[.!?]*\s*|[.!?]+\s*/g : /\P{M}(?:\p{M}|\u200d\P{M}|\p{Emoji_Modifier})*|\p{M}/gu;
                for (const m of input.matchAll(by)) {
                    const s = { segment: m[0], index: m.index, input };
                    if (granularity === 'word') s.isWordLike = /[\p{L}\p{N}]/u.test(m[0]);
                    yield s;
                }
            },
        };
    }
    resolvedOptions() { return { locale: this.#l, granularity: this.#o.granularity || 'grapheme' }; }
}
const classes = { Collator, DateTimeFormat, DisplayNames, ListFormat, Locale, NumberFormat, PluralRules, RelativeTimeFormat, Segmenter };
const Intl = {};
for (const name of Object.keys(classes)) {
    const C = classes[name];
    // Most may also be called without `new`.
    const F = name === 'NumberFormat' || name === 'DateTimeFormat' || name === 'Collator' ? new Proxy(C, { __proto__: null, apply: (C, t, args) => new C(...args) }) : C;
    add(C, { supportedLocalesOf: (l) => l === undefined ? [] : isArray(l) ? l : [l] });
    add(C.prototype, { [Symbol.toStringTag]: 'Intl.' + name, constructor: F });
    Intl[name] = F;
}
Intl.getCanonicalLocales = (l) => l === undefined ? [] : isArray(l) ? [...l] : [`${l}`];
Intl.supportedValuesOf = () => [];
Intl[Symbol.toStringTag] = 'Intl';
const hiddenIntl = {};
add(hiddenIntl, Intl);

add(Number.prototype, {
    toLocaleString(l, o) { return new NumberFormat(l, o).format(this); },
});
add(BigInt.prototype, {
    toLocaleString(l, o) { return new NumberFormat(l, o).format(BigInt(this)); },
});
const local = (usual) => function (l, o) {
    return this.getTime() !== this.getTime() ? 'Invalid Date' : new DateTimeFormat(l, o, usual).format(this);
};
add(Date.prototype, {
    toLocaleString: local('all'),
    toLocaleDateString: local('date'),
    toLocaleTimeString: local('time'),
});
add(String.prototype, {
    localeCompare(other, l, o) {
        return o === undefined ? compare.call(this, other) : new Collator(l, o).compare(this, other);
    },
});
for (const [name, tag] of [['anchor', 'a'], ['big', 'big'], ['bold', 'b'], ['italics', 'i'], ['small', 'small'], ['strike', 'strike'], ['sub', 'sub'], ['sup', 'sup']]) {
    add(String.prototype, { [name]() { return `<${tag}>${this}</${tag}>`; } });
}
add(globalThis, { Iterator, FinalizationRegistry, Intl: hiddenIntl });
})
