// The same step of the code meets different kinds of objects, one after the other: what is
// remembered from one of them must not count for the next.
const get = o => o.x, put = (o, v) => { o.x = v; return o.x }, len = o => o.length, at = (o, i) => o[i], call = o => o.toString();
const t = f => { try { return String(f()) } catch (e) { return e.name } };

class A { x = 1 }
class B extends A { constructor() { super(); this.y = 2 } }
class G { get x() { return 'got ' + this.n } set x(v) { this.n = v } }
const many = {}; for (let i = 0; i < 300; i++) many['k' + i] = i; many.x = 'far';
const frozen = Object.freeze({ x: 'ice' }), fixed = Object.defineProperty({}, 'x', { value: 'fixed', configurable: true });
const proxy = new Proxy({}, { get: (o, k) => 'proxy ' + String(k), set: () => true });
const things = [{ x: 0 }, { y: 1, x: 2 }, { a: 1, b: 2, x: 3 }, new A, new B, new G, many, frozen, fixed, proxy, Object.create({ x: 'up' }), {}, [], 'text', 5, () => 1, function () {}, null, undefined, Object.create(null), new String('abc'), new Map, /x/, new Date(0), Symbol.iterator];
for (let round = 0; round < 2; round++) {
    print(things.map(o => t(() => get(o))).join('|'));
    print(things.map(o => t(() => put(o, 'n' + round))).join('|'));
    print(things.map(o => t(() => { 'use strict'; o.x = 's' + round; return o.x })).join('|'));
    print(things.map(o => t(() => len(o))).join('|'));
}

// Accessors and other things that come up later in what is inherited.
const base = {}, child = Object.create(base);
print(get(child)); base.x = 'base'; print(get(child));
Object.defineProperty(base, 'x', { get() { return this === child }, set(v) { this.z = v }, configurable: true });
print(get(child), put(child, 4), child.z, Object.keys(child));
delete base.x; print(get(child), put(child, 5), Object.keys(child));
Object.defineProperty(base, 'w', { value: 1 });
print(t(() => { 'use strict'; child.w = 2; return child.w }), t(() => { child.w = 2; return child.w }));
Object.prototype.late = 'late'; print({}.late, [].late, 'x'.late, (() => 1).late); delete Object.prototype.late; print({}.late);
const closed = Object.preventExtensions({ q: 1 }); closed.r = 1; closed.q = 2; print(JSON.stringify(closed));

// Removed and put back, in objects small and large.
const small = { a: 1, x: 2, b: 3 }; get(small); delete small.x; print(get(small), at(small, 'b')); small.x = 9; print(get(small), Object.keys(small));
get(many); for (let i = 0; i < 280; i++) delete many['k' + i]; print(get(many), many.k5, many.k290, Object.keys(many).length);

// Elements.
const holes = [1, , 3]; Array.prototype[1] = 'hole'; print(at(holes, 1), 1 in holes, holes.hasOwnProperty(1)); delete Array.prototype[1]; print(at(holes, 1), 1 in holes, 5 in holes, 0 in holes, -1 in holes, 0.5 in holes);
print(at([1, 2], 1), at([1, 2], 2), at([1, 2], -1), at([1, 2], 0.5), at([1, 2], '1'), at('ab', 1), at('ab', 2), at(new Uint8Array([7]), 0), at({ 1: 'one' }, 1), t(() => at(null, 0)));
(function () { arguments[0] = 'z'; print(at(arguments, 0), len(arguments)) })(1, 2);
let n = [5]; n[0]++; n[0] += 2; n[0] <<= 1; print(n[0], n[1] = 4, n.length, n.length = 1, n);
print((() => { const o = { x: 1 }; return [o.x = 2, o.x, (o.x = 3, o.x)] })());

// Letters.
const code = (s, i) => s.charCodeAt(i);
print(code('abc', 0), code('abc', 2), code('abc', 3), code('abc', -1), code('abc', -0.5), code('abc', 1.9), code('abc', '1'), code('abc', NaN), code('abc'), 'abc'.charCodeAt(), code('ab' + 'cdefghijklmnopqrstuvwxyz'.repeat(3), 40), code('x', 2 ** 32), code('x', Infinity));
print(String.prototype.charCodeAt.call(123, 1), [0].map.call('ab', c => c.charCodeAt(0)), t(() => String.prototype.charCodeAt.call(null, 0)));
const own = String.prototype.charCodeAt; String.prototype.charCodeAt = () => 'mine'; print(code('abc', 0)); String.prototype.charCodeAt = own; print(code('abc', 0));
String.prototype.first = function () { return typeof this + this[0] }; print('abc'.first(), call('s'), call(5), call([1, 2]), call({})); delete String.prototype.first;

// Results that go to a variable, to a condition, or stay.
let r = 0, u, s = 'a'; r = r + 1; u = r - 0; s = 1 * 3; print(r, u, s); s = 'b'; s = s + 1; print(s, typeof s);
if (!(r > 2)) print('no'); if (r === 1 && s !== 1) print('yes'); print(!r, !!r, !(r < 2), r == '1', null == undefined, NaN !== NaN, 'a' + 'b' === 'ab', 0 === -0);
print(typeof r, typeof s, typeof null, typeof undefined, typeof print, typeof {}, typeof Symbol(), typeof 1n, typeof true, typeof nothing);
print(-0.5 | 0, 2 ** 31 | 0, 1e20 >>> 0, 1 / (0 * -1), 'abcdef'.slice(1.7, -1.2), 'abc'.at(-0.5), [1, 2, 3].slice(NaN), 'abc'.substring(2.9, 0));

// Names made anew each time are the same names.
const o = {}; for (let i = 0; i < 40; i++) o['n' + i % 4] = (o['n' + i % 4] || 0) + 1; print(JSON.stringify(o));
print(['a', 'ab', 'abcdefghijk', 'abcdefghijkl', '', 'é€', '\ud83d\ude00'].map(k => ({ [k]: k.length })[k.split('').join('')]).join());
