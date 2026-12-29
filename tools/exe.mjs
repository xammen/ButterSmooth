// Looks at the finished program before anybody gets it: `node tools/exe.mjs path/to/ButterSmooth.exe [version]`.
// It has to say truthfully what it is, ask for no rights, and take its libraries from Windows alone.
import { readFileSync } from 'node:fs';

const [file, version] = process.argv.slice(2);
const d = readFileSync(file);
const wrong = [];
const check = (ok, what) => ok || wrong.push(what);

const pe = d.readUInt32LE(0x3c), opt = pe + 24;
check(d.readUInt16LE(opt) === 0x20b, 'not a 64-bit program');
const sections = Array.from({ length: d.readUInt16LE(pe + 6) }, (_, i) => {
  const s = opt + d.readUInt16LE(pe + 20) + 40 * i;
  return { name: d.toString('latin1', s, s + 8).replace(/\0+$/, ''), size: d.readUInt32LE(s + 8), rva: d.readUInt32LE(s + 12), raw: d.readUInt32LE(s + 16), at: d.readUInt32LE(s + 20), flags: d.readUInt32LE(s + 36) };
});
const at = rva => {
  const s = sections.find(s => s.rva <= rva && rva < s.rva + Math.max(s.size, s.raw));
  return rva - s.rva + s.at;
};
const directory = n => d.readUInt32LE(opt + 112 + 8 * n);

// Address space layout, no code from data.
const how = d.readUInt16LE(opt + 70);
check(how & 0x40 && how & 0x20 && how & 0x100, 'ASLR or DEP is missing');
for (const s of sections) check(!(s.flags & 0x20000000 && s.flags & 0x80000000), `${s.name} can be written and run`);

// LOAD_LIBRARY_SEARCH_SYSTEM32: nothing that lies next to the program is taken for a library of Windows.
const config = directory(10);
check(config && d.readUInt16LE(at(config) + 0x4e) === 0x800, 'libraries are looked for next to the program (DependentLoadFlags)');

const resources = {};
const walk = (offset, type) => {
  const base = at(directory(2)), t = base + offset;
  for (let i = 0; i < d.readUInt16LE(t + 12) + d.readUInt16LE(t + 14); i++) {
    const id = d.readUInt32LE(t + 16 + 8 * i), to = d.readUInt32LE(t + 20 + 8 * i), kind = type ?? id;
    if (to & 0x80000000) walk(to & 0x7fffffff, kind);
    else (resources[kind] ??= []).push(d.subarray(at(d.readUInt32LE(base + to)), at(d.readUInt32LE(base + to)) + d.readUInt32LE(base + to + 4)));
  }
};
if (directory(2)) walk(0);
check(resources[14], 'no icon');
const manifest = resources[24]?.[0].toString('utf8') ?? '';
check(/level="asInvoker"/.test(manifest) && !/uiAccess="true"/.test(manifest), 'the manifest does not say asInvoker, or wants uiAccess');
const says = resources[16]?.[0].toString('utf16le') ?? '';
for (const s of ['CompanyName', 'ProductName', 'FileDescription', 'FileVersion', 'LegalCopyright', 'OriginalFilename', 'ButterSmooth.exe', version ?? '']) check(says.includes(s), `the version resource does not have: ${s}`);

console.log(`${file}: ${d.length} bytes, ${sections.map(s => s.name).join(' ')}`);
for (const w of wrong) console.error(`wrong: ${w}`);
process.exit(wrong.length ? 1 : 0);
