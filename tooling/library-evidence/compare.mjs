// Offline report. Check pixel identity separately from the workflow assertions.
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { chromium } from '@playwright/test';

const root = process.env.LIBRARY_EVIDENCE;
if (!root) throw Error('Run tooling/slint-library-check.ps1');
const phase = (name) => readFileSync(join(root, name + '.status'), 'utf8').trim();
if (phase('reference') !== 'passed' || !['passed', 'passed-artwork'].includes(phase('native')))
  throw Error('Complete Reference and Native checks for the same run before comparing.');
const artwork = phase('native') === 'passed-artwork';
const stages = [
  'sample',
  'page2',
  'details',
  'progression',
  'imported',
  'filtered',
  'start',
  'score-map',
  'replay-manager',
  'collection-manager',
  'beatmap-explorer',
];
const data = [];
let missing = 0;
const duplicate = [];
const browser = await chromium.launch({ headless: true });
try {
  const tab = await browser.newPage();
  for (const stage of stages)
    // Additional artwork cases exist only in the native gallery.
    for (const host of stages.indexOf(stage) > 7 ? ['toolbox', 'standalone'] : ['toolbox'])
      for (const size of ['1440x900', '480x800']) {
        const label = host + '-' + stage + '-' + size;
        const image = (kind) => {
          const f = join(root, kind, label + '.png');
          return existsSync(f)
            ? 'data:image/png;base64,' + readFileSync(f).toString('base64')
            : null;
        };
        const a = image('tauri'),
          b = image('slint');
        if (stages.indexOf(stage) > 7 && !artwork) continue;
        if (stages.indexOf(stage) <= 7 ? !a || !b : !b) missing++;
        if (stage === 'details') {
          const prior = data.find(
            (row) => row.host === host && row.size === size && row.stage === 'page2',
          );
          if (a && prior?.a === a) duplicate.push('tauri/' + label);
          if (b && prior?.b === b) duplicate.push('slint/' + label);
        }
        if (!a && !b) continue;
        const diff = await tab.evaluate(
          async ({ a, b, size, stage }) => {
            const [width, height] = size.split('x').map(Number);
            async function pixels(src) {
              if (!src) return null;
              const img = new Image();
              img.src = src;
              await img.decode();
              if (img.naturalWidth !== width || img.naturalHeight !== height)
                throw Error(
                  'Unexpected viewport ' +
                    img.naturalWidth +
                    'x' +
                    img.naturalHeight +
                    ' expected ' +
                    size,
                );
              const canvas = document.createElement('canvas');
              canvas.width = width;
              canvas.height = height;
              const ctx = canvas.getContext('2d');
              ctx.drawImage(img, 0, 0);
              return new Uint32Array(ctx.getImageData(0, 0, width, height).data.buffer);
            }
            const left = await pixels(a),
              right = await pixels(b);
            if (!left || !right) return null;
            if (stage === 'progression' && width === 1440) {
              // A renderer that ignores rotation leaves disconnected flat dashes.
              // The released sample's steep V occupies over 300 vertical rows.
              for (const pixels of [left, right]) {
                let rows = 0;
                for (let y = 460; y < height; y++) {
                  for (let x = 850; x < width - 30; x++) {
                    const rgb = pixels[y * width + x];
                    if (
                      (rgb & 255) > 155 &&
                      ((rgb >> 8) & 255) < 170 &&
                      ((rgb >> 16) & 255) > 105 &&
                      (rgb & 255) - ((rgb >> 8) & 255) > 42
                    ) {
                      rows++;
                      break;
                    }
                  }
                }
                if (rows < 200)
                  throw Error('Progression line disconnected or absent (' + rows + ' rows)');
              }
            }
            if (stage === 'score-map') {
              const terrain = (pixels) => {
                let area = 0;
                for (const rgb of pixels) {
                  if (((rgb >> 16) & 255) - (rgb & 255) > 55) area++;
                }
                return area;
              };
              if (terrain(left) < width * height * 0.08 || terrain(right) < terrain(left) * 0.45)
                throw Error('Missing or clipped Score map terrain');
            }
            let changed = 0;
            for (let i = 0; i < left.length; i++) if (left[i] !== right[i]) changed++;
            return { changed, percent: +((changed / left.length) * 100).toFixed(2) };
          },
          { a, b, size, stage },
        );
        data.push({ label, stage, host, size, a, b, diff });
      }
} finally {
  await browser.close();
}
const pairs = data.filter((d) => d.diff);
const exact = pairs.filter((d) => !d.diff.changed);
const timings = JSON.parse(
  readFileSync(join(root, 'native.status.timings.json'), 'utf8').replace(/^\uFEFF/, ''),
).filter((entry) => entry.Case.startsWith('score-'));
const summary = {
  timings,
  pairs: pairs.length,
  exact: exact.length,
  missing,
  duplicate,
  results: data.map((d) => ({ label: d.label, tauri: !!d.a, slint: !!d.b, diff: d.diff })),
};
writeFileSync(join(root, 'summary.json'), JSON.stringify(summary, null, 2));
const html = `<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1">
<title>Library comparisons</title><style>
body{font:15px/1.45 system-ui;background:#101115;color:#ececf3;margin:20px}
header{display:flex;gap:12px;align-items:center;flex-wrap:wrap}h1{margin:0 auto 0 0;font-size:20px}
select,button{font:inherit;color:inherit;background:#191b22;border:1px solid #616271;border-radius:10px;padding:8px;max-width:100%}button:hover,:focus-visible{border-color:#ff9aca}
main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px}main.stack{display:block}
main.overlay{display:grid;grid-template-columns:1fr;justify-items:center}
main.overlay figure{grid-area:1/1}
main.overlay figcaption{display:none}
main.overlay figure+figure{opacity:var(--mix,.5)}
#blend{display:flex;align-items:center;gap:12px;justify-content:center;padding:10px}
#blend[hidden]{display:none}
#mix{width:min(50vw,480px);accent-color:#ee86b3}figure{margin:0;text-align:center}img{max-width:100%}figcaption{margin:6px;font-weight:600}p{color:#bbc0d0}
details{padding:10px 0}summary{cursor:pointer}table{border-collapse:collapse}th,td{padding:6px 10px;text-align:right;border-bottom:1px solid #393b46}th:first-child,td:first-child{text-align:left}
img:not([src]){display:none}figure:has(img:not([src])){color:#bbc0d0}
@media(max-width:780px){main{display:block}}
</style>
<header><h1>Library comparisons</h1><select aria-label="View"></select><button id=prev>Previous</button><button id=next>Next</button><button id=stack>Stack views</button><button id=overlay aria-pressed=false>Overlay</button></header>
<label id=blend hidden>Tauri <input type=range min=0 max=100 value=50 id=mix aria-label="Slint opacity"> Slint</label>
<p id=info></p>
<main><figure><figcaption>Tauri frontend · Chromium</figcaption><img alt="Reference unavailable"></figure><figure><figcaption>Slint · Windows desktop</figcaption><img alt="Native capture unavailable"></figure></main>
<details><summary>Score Explorer timings</summary>
<p>Windows software renderer, milliseconds. Sample includes the first eight illustrations and saving the PNG. Page callback measures the query and model update. It excludes rendering and does not represent end-to-end latency.</p>
<table><thead><tr><th>Host and viewport</th><th>Sample</th><th>Page callback</th><th>Save page PNG</th></tr></thead><tbody>${timings.map((row) => '<tr><td>' + row.Case.slice(6) + '</td><td>' + row['PhaseMilliseconds-1'] + '</td><td>' + (row.PageCallbackMicroseconds / 1000).toFixed(3) + '</td><td>' + row['CaptureMilliseconds-page2'] + '</td></tr>').join('')}</tbody></table></details>
<p>Synthetic data only. Browser imports use a simulated reply. Desktop imports read a temporary stable scores.db. Pixel differences include font rendering. They do not measure feature coverage. Artwork workflow images show native checks only.</p>
<script>
const rows=${JSON.stringify(data)},pick=document.querySelector('select'),images=document.querySelectorAll('img')
const names={sample:'Sample',page2:'Page 2',details:'Play details',progression:'Progression',imported:'Imported scores',filtered:'Noa only',start:'Start', 'score-map':'Score map', 'replay-manager':'Replay Manager', 'collection-manager':'Collection Manager','beatmap-explorer':'Beatmap Explorer'}
rows.forEach((r,i)=>pick.add(new Option(names[r.stage]+' · '+r.host+' · '+r.size.replace('x','×'),i)))
const main=document.querySelector('main'),overlay=document.getElementById('overlay'),mix=document.getElementById('mix'),blend=document.getElementById('blend')
function toggleOverlay(on){
 main.classList.toggle('overlay',on)
 overlay.setAttribute('aria-pressed',String(on))
 blend.hidden=!on
 document.getElementById('stack').disabled=on
}
overlay.onclick=()=>toggleOverlay(!main.classList.contains('overlay'))
mix.oninput=()=>main.style.setProperty('--mix',mix.value/100)
function show(){
 const row=rows[pick.selectedIndex]
 overlay.disabled=!row.diff
 if(!row.diff)toggleOverlay(false)
 const captions=document.querySelectorAll('figcaption')
 images[0].alt=names[row.stage]+' in Tauri'
 images[1].alt=names[row.stage]+' in Slint'
 captions[0].textContent=row.a?'Tauri frontend · Chromium':'No browser reference for this native check'
 captions[1].textContent=row.b?'Slint · Windows desktop':'No native capture for this reference'
 ;[row.a,row.b].forEach((src,i)=>{if(src)images[i].src=src;else images[i].removeAttribute('src')})
 document.getElementById('info').textContent=row.diff?row.diff.percent+'% of pixels differ at '+row.size:'One capture available'
}
pick.onchange=show
for(const [id,delta] of [['next',1],['prev',-1]])document.getElementById(id).onclick=()=>{pick.selectedIndex=(pick.selectedIndex+rows.length+delta)%rows.length;show()}
document.getElementById('stack').onclick=e=>{e.target.textContent=document.querySelector('main').classList.toggle('stack')?'Side by side':'Stack views'}
if(rows.length)show()
</script></html>`;
writeFileSync(join(root, 'comparison.html'), html);
console.log(
  pairs.length +
    ' pairs, ' +
    exact.length +
    ' pixel-identical, ' +
    missing +
    ' incomplete required pairs',
);
if (duplicate.length) console.error('Details did not change the framebuffer', duplicate);
if (missing || duplicate.length) process.exitCode = 1;
