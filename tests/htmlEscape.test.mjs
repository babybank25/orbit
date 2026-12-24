import assert from "node:assert/strict";
import { escapeHtml } from "../.tmp/html-escape/htmlEscape.js";

assert.equal(
  escapeHtml(`<img src=x onerror="alert('1')">`),
  "&lt;img src=x onerror=&quot;alert(&#39;1&#39;)&quot;&gt;",
);
assert.equal(escapeHtml("Tom & Jerry"), "Tom &amp; Jerry");
assert.equal(escapeHtml("ภาษาไทย"), "ภาษาไทย");

console.log("html escape checks passed");
