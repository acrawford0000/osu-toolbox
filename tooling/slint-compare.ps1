# Compare two distinct, unmodified captures of the same state and physical size.
# Identify each source with its build, host and state. Reference is on the left.
# Requires Node and pngjs (resolvable by Node or supplied as a package directory).
# Exit 0 = exact RGBA match, 1 = differences, 2 = comparison failed.
[CmdletBinding()]
param(
    [string]$Reference,
    [string]$Candidate,
    [string]$ReferenceSource,
    [string]$CandidateSource,
    [string]$Output,
    [string]$PngjsPath
)
$ErrorActionPreference = 'Stop'
try {
    foreach ($name in 'Reference','Candidate','ReferenceSource','CandidateSource','Output') {
        if ([string]::IsNullOrWhiteSpace($PSBoundParameters[$name])) { throw "Missing -$name" }
    }
    $module = if ($PngjsPath) { (Resolve-Path -LiteralPath $PngjsPath).ProviderPath } else { 'pngjs' }
    $compare = @'
const fs = require('node:fs');
const path = require('node:path');
const { createHash } = require('node:crypto');
const [modulePath, left, right, leftSource, rightSource, output] = process.argv.slice(2);

function readCapture(PNG, input, source) {
    const file = fs.realpathSync(input);
    const stat = fs.statSync(file, { bigint: true });
    if (!stat.isFile() || path.extname(file).toLowerCase() !== '.png') {
        throw Error('Expected a PNG file: ' + input);
    }
    const bytes = fs.readFileSync(file);
    let image;
    try {
        image = PNG.sync.read(bytes, { checkCRC: true });
    } catch (error) {
        throw Error('Invalid PNG ' + input + ': ' + error.message);
    }
    if (image.depth > 8) throw Error('Cannot compare 16-bit captures losslessly: ' + input);
    const sha256 = createHash('sha256').update(bytes).digest('hex');
    return { image, stat, info: { file: path.basename(file), source, sha256 } };
}

function compare() {
    const { PNG } = require(modulePath);
    const a = readCapture(PNG, left, leftSource);
    const b = readCapture(PNG, right, rightSource);
    if (a.stat.dev === b.stat.dev && a.stat.ino === b.stat.ino) {
        throw Error('Supply two distinct capture files');
    }
    const { width, height, data: ref } = a.image;
    const { width: w, height: h, data: actual } = b.image;
    if (width !== w || height !== h) {
        throw Error('Capture size mismatch: ' + width + 'x' + height + ' vs ' + w + 'x' + h);
    }

    const pair = new PNG({ width: width * 2, height });
    const overlay = new PNG({ width, height });
    const diff = new PNG({ width, height });
    const stride = width * 4;
    for (let row = 0; row < ref.length; row += stride) {
        ref.copy(pair.data, row * 2, row, row + stride);
        actual.copy(pair.data, row * 2 + stride, row, row + stride);
    }
    let changedPixels = 0, maxChannelDelta = 0, totalDelta = 0;
    for (let i = 0; i < ref.length; i += 4) {
        let delta = 0;
        for (let j = i; j < i + 4; j++) {
            const d = Math.abs(ref[j] - actual[j]);
            delta = Math.max(delta, d);
            totalDelta += d;
            overlay.data[j] = Math.round((ref[j] + actual[j]) / 2);
        }
        if (delta) changedPixels++;
        maxChannelDelta = Math.max(maxChannelDelta, delta);
        // Opaque magenta marks any change, including a one-step alpha difference.
        diff.data.writeUInt32BE(delta ? 0xff00ffff : 0x000000ff, i);
    }
    const pixels = width * height;
    const stats = {
        reference: a.info, candidate: b.info, width, height, pixels, changedPixels,
        changedPercent: 100 * changedPixels / pixels, maxChannelDelta,
        meanAbsoluteChannelDelta: totalDelta / ref.length,
        comparison: 'Exact RGBA8, no masks. Magenta = changed, black = identical.'
    };
    fs.mkdirSync(output);
    function save(name, bytes) {
        fs.writeFileSync(path.join(output, name), bytes, { flag: 'wx' });
    }
    save('side-by-side.png', PNG.sync.write(pair));
    save('overlay.png', PNG.sync.write(overlay));
    save('diff.png', PNG.sync.write(diff));
    save('stats.json', JSON.stringify(stats, null, 2) + '\n');
    console.log(changedPixels + '/' + pixels + ' pixels changed. ' + path.resolve(output));
    return changedPixels ? 1 : 0;
}

try {
    process.exitCode = compare();
} catch (error) {
    console.error(error.message);
    process.exitCode = 2;
}
'@
    $PSNativeCommandUseErrorActionPreference = $false
    $compare | node - $module $Reference $Candidate $ReferenceSource $CandidateSource $Output
    exit $LASTEXITCODE
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 2
}
