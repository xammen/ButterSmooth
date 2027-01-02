// THIRD-PARTY-LICENSES.txt: the notices of everything of others that is in ButterSmooth.exe.
//   node tools/licences.mjs           writes it
//   node tools/licences.mjs --check   says whether it is up to date, and changes nothing
// The crates are those Cargo builds into the program for Windows, and their texts come from the sources Cargo has fetched
// already. Tools that only run while it is built are not in it, so neither are they here.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('..', import.meta.url)), OUT = join(ROOT, 'THIRD-PARTY-LICENSES.txt'), TARGET = 'x86_64-pc-windows-msvc';
const cargo = (...a) => execFileSync('cargo', a, { cwd: ROOT, encoding: 'utf8', maxBuffer: 1 << 28 });
const read = f => readFileSync(f, 'utf8').replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n').split('\n').map(l => l.trimEnd()).join('\n').trim();
const fail = t => { console.error(t); process.exit(1); };

const used = new Set(cargo('tree', '--locked', '-p', 'smooth-shell', '-e', 'normal,no-proc-macro', '--target', TARGET, '--prefix', 'none', '-f', '{p}').split('\n')
  .map(l => l.match(/^(\S+) v(\S+)/)).filter(Boolean).map(m => `${m[1]} ${m[2]}`));
const all = JSON.parse(cargo('metadata', '--locked', '--format-version', '1', '--filter-platform', TARGET)).packages;
const crates = all.filter(p => p.source && used.has(`${p.name} ${p.version}`)).sort((a, b) => a.name < b.name ? -1 : a.name > b.name ? 1 : a.version < b.version ? -1 : 1);

// What lies in vendor has no address of its own for Cargo. Its part is written by hand below, so nothing may come in there unseen.
const beside = all.filter(p => !p.source && !p.name.startsWith('smooth-') && used.has(`${p.name} ${p.version}`)).map(p => p.name);
if (beside.join() !== 'tinyasr') fail(`in vendor: "${beside}". Say what they ask for in tools/licences.mjs.`);

// Where there is a choice we take the first of these.
const TAKE = [['MIT', /^licen[cs]e-mit/i], ['Zlib', /^licen[cs]e(-zlib)?(\.(md|txt))?$/i]];
const groups = new Map();
for (const p of crates) {
  const dir = dirname(p.manifest_path), files = readdirSync(dir), says = p.license ?? '';
  if (/\bAND\b/.test(says)) fail(`${p.name}: "${says}" asks for more than one licence. Teach that to tools/licences.mjs.`);
  const [name, pattern] = TAKE.find(([n]) => says.split(/\s*(?:\bOR\b|\/|[()])\s*/).includes(n)) ?? fail(`${p.name}: no licence we know in "${says}"`);
  const file = files.find(f => pattern.test(f)) ?? files.find(f => /^(licen[cs]e|copying)(\.(md|txt))?$/i.test(f)) ?? fail(`${p.name} brings no text of its licence`);
  const text = read(join(dir, file)), key = name + text;
  if (!groups.has(key)) groups.set(key, { name, text, who: [] });
  groups.get(key).who.push(`${p.name} ${p.version}${p.repository ? `  ${p.repository}` : ''}`);
  // What Apache calls a notice has to go along as well.
  for (const n of files.filter(f => /^notice/i.test(f))) groups.get(key).text += `\n\n${read(join(dir, n))}`;
}

const line = '='.repeat(100), part = (title, who, text) => `${line}\n${title}\n${who.map(w => `  ${w}\n`).join('')}${line}\n\n${text}\n`;
const res = f => read(join(ROOT, 'crates/shell/res', f));
// It comes with the compiler, so what belongs to it is written down beside this script.
const ASR = read(join(ROOT, 'vendor/tinyasr/README.md')).match(/`([0-9a-f]{40})`/)?.[1] ?? fail('vendor/tinyasr/README.md does not say which revision it is');
const RUST = read(join(ROOT, 'tools/rust-std.txt'));
const parts = [
  `Notices of others in ButterSmooth

ButterSmooth itself is under the GNU General Public License, version 3; its text is in the file LICENSE and at
https://www.gnu.org/licenses/gpl-3.0.txt, and its source at https://github.com/xammen/ButterSmooth. NOTICE.md
there has the terms that add to that licence as its section 7 allows: keep the credit, and give a changed version a name of its own.
It started as a fork of Smooth by fursonek, https://github.com/fursonek/smooth, under the same licence.

ButterSmooth.exe also contains the work named below. Where its authors give a choice between licences, the one printed here is taken.
This file is written by tools/licences.mjs.
`,
  ...[...groups.values()].map(g => part(`${g.name} licence, for the crate${g.who.length > 1 ? 's' : ''}`, g.who, g.text)),
  part('MIT licence and others, for the standard library of Rust', ['https://github.com/rust-lang/rust'], RUST),
  part('Apache License 2.0, for the speech recognition behind dictation', [`tinyasr  https://github.com/dkaraush/tinyasr at ${ASR}`],
    `Not changed. The files it needs for a language are not in ButterSmooth.exe: they are fetched from the same place when somebody asks for
dictation, and are under the same licence. Their authors trained them for the most part on YODAS v3 by ESPnet, https://huggingface.co/datasets/espnet/yodas3,
under CC BY 3.0, https://creativecommons.org/licenses/by/3.0/. The page of that collection names the sources.

${read(join(ROOT, 'vendor/tinyasr/LICENSE'))}`),
  part('MIT licence, for hearing whether somebody speaks', ['Silero VAD  https://github.com/snakers4/silero-vad'], res('dictation/LICENSE-silero-vad.txt')),
  part('SIL Open Font License 1.1, for the letters of our name', ['Departure Mono by Helena Zhang  https://departuremono.com'], res('pixel/DepartureMono-OFL.txt')),
  part('Unicode License v3, for the names, the words and the order of the emojis', ['Unicode Emoji and CLDR  https://cldr.unicode.org'], res('emoji/LICENSE-unicode.txt')),
  part('MIT licence, for the marks of OpenAI, Grok, Gemini and Antigravity', ['lobe-icons  https://github.com/lobehub/lobe-icons'], res('makers/LICENSE-lobe-icons.txt')),
  part('MIT licence, for the mark of Orange', ['Boosted  https://boosted.orange.com'], res('marks/LICENSE-boosted.txt')),
  part('GNU General Public License, version 3, for the mark of Proton Mail', ['ProtonMail/WebClients  https://github.com/ProtonMail/WebClients'], 'The text is in the file LICENSE.'),
  part('CC0 1.0, nothing asked for, for other marks', ['Simple Icons  https://simpleicons.org'], 'https://creativecommons.org/publicdomain/zero/1.0/'),
  part('Trademarks', [], `The names and marks of services belong to their owners. They are used to say which service something is about, and for nothing else.
They are not covered by the licence of ButterSmooth.

The drawings of Gmail, Yahoo, Fastmail and Free are those of Google, Yahoo, Fastmail and Free themselves, from their own websites, which
state no licence for them. They are only there to name the service somebody connects a mailbox of.
The drawings of SFR and Google Maps are from Wikimedia Commons.
The logo and the signs of Spotify are those Spotify hands out to programs that work with it:
https://developer.spotify.com/documentation/design. Where each mark comes from is written in crates/shell/res/marks/README.md
and crates/shell/res/makers/README.md.

The sounds, the icons of ButterSmooth and all its other pictures are its own.`),
];

const text = parts.join('\n');
if (process.argv.includes('--check')) {
  if (!existsSync(OUT) || read(OUT) !== text.trim()) fail('THIRD-PARTY-LICENSES.txt is not up to date. Run: node tools/licences.mjs');
  console.log(`THIRD-PARTY-LICENSES.txt is up to date: ${crates.length} crates`);
} else {
  writeFileSync(OUT, text.trimEnd() + '\n');
  console.log(`${crates.length} crates, ${groups.size} texts, ${text.length} letters`);
}
