// The number of the extension is the beginning of the SHA-256 of its public key, in the letters a to p.
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
const at = f => new URL(`../${f}`, import.meta.url);
const { key } = JSON.parse(readFileSync(at('manifest.json')));
const id = [...createHash('sha256').update(Buffer.from(key, 'base64')).digest('hex').slice(0, 32)].map(c => String.fromCharCode(97 + parseInt(c, 16))).join('');
const said = readFileSync(at('ID'), 'utf8').trim();
if (id !== said) throw new Error(`the key says ${id}, the file ${said}`);
console.log('the number and the key belong together');
