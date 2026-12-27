import {test} from "node:test";
import assert from "node:assert/strict";
import {parseDevice,preferredLanguage} from "../src/lib/browser-data.ts";
test("language follows browser preferences, with three explicit supported languages",()=>{assert.equal(preferredLanguage(["fr-FR","es-MX"]),"es");assert.equal(preferredLanguage(["ar-EG"]),"ar");assert.equal(preferredLanguage(["de"]),"en")});
test("device inference never pretends to know an unreported architecture or Dust version",()=>{const d=parseDevice("Mozilla/5.0 (Windows NT 10.0) Chrome/150.0");assert.equal(d.platform,"windows");assert.equal(d.arch,null);assert.equal(d.browser,"Chrome");assert.equal(parseDevice("Mozilla/5.0 Dust/0.9.0 Win64 x64").version,"0.9.0");assert.equal(parseDevice("Mozilla/5.0 (Linux; Android 15) Chrome/150.0").platform,"other")});
