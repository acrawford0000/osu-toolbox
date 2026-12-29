/** Build a local-only, self-contained viewer UI review from paired captures. */
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [reference, native, output] = process.argv.slice(2);
if (!output) throw new Error('Expected Tauri folder, Slint folder, output HTML');
const pairs = {};
for (const host of ['toolbox', 'standalone']) {
  for (const [width, height] of [
    [1440, 900],
    [1150, 733],
    [480, 800],
  ]) {
    for (const page of ['main', 'options', 'windows', 'search']) {
      const key = [host, width, page].join('-');
      const images = [reference, native].map((dir) => {
        const png = readFileSync(join(dir, key + '.png'));
        if (
          png.toString('ascii', 1, 4) !== 'PNG' ||
          png.readUInt32BE(16) !== width ||
          png.readUInt32BE(20) !== height
        )
          throw new Error('Wrong image size for ' + key);
        return 'data:image/png;base64,' + png.toString('base64');
      });
      if (images[0] === images[1]) throw new Error('Duplicate captures for ' + key);
      for (const [prior, previous] of Object.entries(pairs)) {
        if (
          prior.startsWith(host + '-' + width + '-') &&
          images.some((src, i) => previous[i] === src)
        )
          throw new Error('Duplicate page captures for ' + prior + ' and ' + key);
      }
      pairs[key] = images;
    }
  }
}
writeFileSync(
  output,
  `<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>Replay Viewer comparison</title>
<style>body{background:#101117;color:#eee;font:15px system-ui;margin:20px}header,main{display:flex;gap:14px;align-items:center}header{flex-wrap:wrap}h1{font-size:20px}select{background:#242530;color:inherit;font:inherit;border:1px solid #757683;border-radius:8px;padding:7px}figcaption{font-weight:650;margin:10px 0}figure{flex:1;min-width:0;margin:0}img{display:block;max-width:100%;height:auto;margin:auto}p{color:#c3c4ce}main{align-items:start}@media(max-width:800px){main{display:block}}</style>
<header><h1>Replay Viewer</h1>
<select aria-label="Host"><option value="toolbox">Toolbox</option><option value="standalone">Standalone</option></select>
<select aria-label="Viewport"><option value="1440">1440 × 900 · Dark</option><option value="1150">1150 × 733 · Dark</option><option value="480">480 × 800 · Light</option></select>
<select aria-label="Screen"><option value="main">Playback</option><option value="options">Viewer options</option><option value="windows">Linked windows</option><option value="search">Search replays</option></select>
<select aria-label="Comparison"><option>Side by side</option><option>Tauri</option><option>Slint</option></select></header>
<p>Mayday · 03:32.000 · Each size uses a different local replay and skin, matched across both viewers. Audio omitted.</p>
<main><figure><figcaption>Tauri frontend · Offline fixture</figcaption><img alt="Tauri screenshot"></figure><figure><figcaption>Slint · Windows software renderer</figcaption><img alt="Slint screenshot"></figure></main>
<script>
const pairs=${JSON.stringify(pairs)};
const menus=Array.from(document.querySelectorAll('select'));
function show(){
 const key=menus.slice(0,3).map(s=>s.value).join('-');
 document.querySelectorAll('figure').forEach((f,i)=>{
 f.hidden=menus[3].selectedIndex!==0&&menus[3].selectedIndex!==i+1;
 f.querySelector('img').src=pairs[key][i];
 });
}
menus.forEach(m=>m.onchange=show);show();
</script></html>`,
  { flag: 'wx' },
);
console.log(Object.keys(pairs).length + ' verified pairs');
