// A portable review artifact made exclusively from isolated native captures.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
const [folder, revision, file] = process.argv.slice(2);
if (!/^[a-f0-9]{7,40}$/.test(revision)) throw Error('Pass a short commit hash');
const rows = [];
for (const host of ['toolbox', 'replay-viewer', 'skin-studio']) {
  const source = join(folder, 'gpu-' + host);
  for (const name of readdirSync(source).sort()) {
    if (!/^[a-z-]+\.png$/.test(name)) continue;
    const data = ['gpu', 'software'].map((backend) =>
      readFileSync(join(folder, backend + '-' + host, name)),
    );
    if (!data[0].subarray(16, 24).equals(data[1].subarray(16, 24)))
      throw Error('Capture dimensions differ');
    rows.push({
      label: host + ' / ' + name.slice(0, -4),
      images: data.map((p) => 'data:image/png;base64,' + p.toString('base64')),
    });
  }
}
if (!rows.length) throw Error('Missing captures');
writeFileSync(
  file,
  `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Native Toolbox · Renderer comparisons</title>
<style>
body{color:#f4f4f6;background:#121319;font:15px system-ui;max-width:1500px;margin:auto;padding:20px}
h1{font-size:23px;margin:0 0 6px}p{color:#c5c6ce;margin-top:6px}section{display:flex;gap:16px;align-items:center;flex-wrap:wrap}
select,button{font:inherit;color:inherit;background:#272832;padding:.55em;border:1px solid #515263;border-radius:6px}
input{flex:1;min-width:160px;accent-color:#ff80b4}figure{margin:16px 0;position:relative}
img{display:block;width:100%;height:auto}#topLayer{position:absolute;inset:0}#rule{position:absolute;top:0;bottom:0;width:2px;background:#ff80b4;pointer-events:none}
</style><h1>Native Toolbox · ${revision}</h1><p>Both sides show compiled Slint windows. The captures use temporary test data. Move the divider to compare rendering, or select either endpoint for a full view.</p>
<section><select aria-label="Window and screen" id="choice"></select><button id="prev">Previous</button><button id="next">Next</button><span>GPU</span><input type="range" id="split" value="50" aria-label="Percentage shown with GPU"><span>Software</span></section>
<figure><img id="base" alt="Software"><img id="topLayer" alt="GPU"><span id="rule"></span></figure>
<script>
const rows=${JSON.stringify(rows)};
const get=id=>document.getElementById(id), choice=get('choice'),split=get('split');
rows.forEach((r,i)=>choice.add(new Option(r.label,i)));
function update(){const r=rows[choice.selectedIndex];get('base').src=r.images[1];get('topLayer').src=r.images[0]}
choice.onchange=update;choice.value=String(Math.max(0,rows.findIndex(r=>r.label==='toolbox / settings')));
for(const [name,d] of [['prev',-1],['next',1]])get(name).onclick=()=>{choice.selectedIndex=(choice.selectedIndex+d+rows.length)%rows.length;update()};
split.oninput=()=>{get('rule').style.left=split.value+'%';get('topLayer').style.clipPath='inset(0 '+(100-split.value)+'% 0 0)'};
update();split.oninput();
</script></html>`,
  { flag: 'wx' },
);
console.log(rows.length + ' renderer pairs');
