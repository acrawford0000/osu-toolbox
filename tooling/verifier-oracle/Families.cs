// All media payloads are generated locally without game data or external codecs.
using System.Buffers.Binary;
using System.IO.Compression;
using System.Text;

static partial class Fixtures
{
    static byte[] Media(Action<BinaryWriter> write)
    {
        using var buffer = new MemoryStream();
        using var output = new BinaryWriter(buffer, Encoding.ASCII);
        write(output);
        return buffer.ToArray();
    }

    // Signed 16-bit PCM with alternating square pulses and adjustable attack.
    static byte[] Wave(int frames, int rate = 8000, int channels = 2, int delay = 0,
                       int left = 1, int right = 1) => Media(w =>
    {
        var size = frames * channels * 2;
        w.Write("RIFF"u8);
        w.Write(36 + size);
        w.Write("WAVEfmt "u8);
        w.Write(16);
        w.Write((short)1);
        w.Write((short)channels);
        w.Write(rate);
        w.Write(rate * channels * 2);
        w.Write((short)(channels * 2));
        w.Write((short)16);
        w.Write("data"u8);
        w.Write(size);
        for (int i = 0; i < frames; i++)
        {
            int amplitude = i < delay ? 0 : i % 16 < 8 ? 0x4030 : 0x1030;
            w.Write((short)(left * amplitude));
            if (channels == 2) w.Write((short)(right * amplitude));
        }
    });

    static byte[] Bitmap() => Media(w =>
    {
        // 32 x 32, 24-bit BGR, aligned rows. The extension is varied separately.
        const int size = 32 * 32 * 3;
        w.Write("BM"u8);
        w.Write(54 + size);
        w.Write(0);
        w.Write(54);
        w.Write(40);
        w.Write(32);
        w.Write(32);
        w.Write((short)1);
        w.Write((short)24);
        w.Write(0);
        w.Write(size);
        for (int i = 0; i < 4; i++) w.Write(0);
        w.Write(Enumerable.Repeat((byte)80, size).ToArray());
    });

    static byte[] Mp3() => Media(w =>
    {
        // MPEG-1 layer III, 128 kbps, 48 kHz. Zeroed side information and
        // spectral data encode silence. 42 frames of 1152 samples = 1008 ms.
        var frame = new byte[384];
        new byte[] { 0xff, 0xfb, 0x94, 0x00 }.CopyTo(frame, 0);
        for (int i = 0; i < 42; i++) w.Write(frame);
    });

    static byte[] Png(int width, int height) => Media(w =>
    {
        void Chunk(ReadOnlySpan<byte> type, byte[] data)
        {
            // PNG stores lengths and CRC-32 in network byte order.
            w.Write(BinaryPrimitives.ReverseEndianness(data.Length));
            w.Write(type);
            w.Write(data);
            uint crc = uint.MaxValue;
            foreach (byte value in type.ToArray().Concat(data))
            {
                crc ^= value;
                for (int bit = 0; bit < 8; bit++)
                    crc = (crc >> 1) ^ ((crc & 1) == 1 ? 0xedb88320u : 0);
            }
            w.Write(BinaryPrimitives.ReverseEndianness(~crc));
        }

        w.Write(Convert.FromHexString("89504E470D0A1A0A"));
        Chunk("IHDR"u8, Media(fields =>
        {
            fields.Write(BinaryPrimitives.ReverseEndianness(width));
            fields.Write(BinaryPrimitives.ReverseEndianness(height));
            fields.Write((byte)8);
            fields.Write(0u); // Grayscale, standard compression and filtering, no interlace.
        }));
        using var pixels = new MemoryStream();
        using (var zlib = new ZLibStream(pixels, CompressionLevel.Fastest, leaveOpen: true))
        {
            var row = new byte[width + 1]; // no filter, all black
            for (int y = 0; y < height; y++) zlib.Write(row);
        }
        Chunk("IDAT"u8, pixels.ToArray());
        Chunk("IEND"u8, []);
    });

    static string Pattern(int mode, string name, string notes, string extra = "",
                         string start = "0,400,4,1,0,100,1,0")
    {
        var source = Map(mode: mode, name: name, start: start, extra: extra);
        return source[..source.IndexOf("[HitObjects]", StringComparison.Ordinal)]
            .Replace("SliderMultiplier:1.4", "SliderMultiplier:1")
            + "[HitObjects]\n" + notes + "\n";
    }

    static void AddFamilies(SortedDictionary<string, Dictionary<string,object>> cases)
    {
        void Add(string name, string body) => cases.Add(name, new() { ["Map.osu"] = body });
        const string beat = "64,192,250,1,0,0:0:0:0:\n192,192,500,1,0,0:0:0:0:\n320,192,750,1,0,0:0:0:0:\n448,192,1000,1,0,0:0:0:0:";
        string track = Pattern(0, "Hard", beat, start: Start).Replace("PreviewTime: 84000", "PreviewTime: 0");
        cases["audio-tail"] = new() { ["Map.osu"] = track, ["song.mp3"] = Wave(16384) };
        cases["audio-control"] = new() { ["Map.osu"] = track, ["song.mp3"] = Wave(10240, 10240, 1) };
        cases["audio-corrupt"] = new() { ["Map.osu"] = track, ["song.mp3"] = "No audio data" };
        cases["audio-mp3"] = new() { ["Map.osu"] = track, ["song.mp3"] = Mp3() };
        cases["audio-extension"] = new() {
            ["Map.osu"] = track.Replace("song.mp3", "song.ogg"), ["song.ogg"] = Mp3(),
        };
        foreach (var (name, data) in new Dictionary<string,object> {
            ["control"] = Wave(256), ["short"] = Wave(128), ["delayed"] = Wave(256, delay: 48),
            ["silent"] = Wave(256, left: 0, right: 0), ["left"] = Wave(256, right: 0),
            ["corrupt"] = "No sample data", ["blank"] = Wave(0),
        })
            cases["sample-" + name] = new() { ["Map.osu"] = track, ["soft-hitnormal.wav"] = data };
        cases["finish"] = new() {
            ["Map.osu"] = Pattern(0, "Hard", beat.Replace(",1,0,", ",1,4,"), start: Start),
            ["soft-hitfinish.wav"] = Wave(256),
        };
        Add("muted", Map(objects: "256,192,84000,1,0,0:0:0:9:"));
        Add("muted-control", Map(objects: "256,192,84000,1,0,0:0:0:21:"));
        cases["storyboard"] = new() {
            ["Map.osu"] = Map(events: "Sample,83000,0,\"note.wav\",100"),
            ["Fixture - Afterimage (Mapper).osb"] = "[Events]\nSample,84000,0,\"note.wav\",100\n",
            ["note.wav"] = Wave(256),
        };
        cases["file-list"] = new() {
            ["Map.osu"] = Map(), ["Empty.osu"] = "", ["notes.txt"] = "",
            ["unused.bmp"] = Bitmap(),
        };
        cases["file-list-valid"] = new(cases["file-list"]);
        cases["file-list-valid"].Remove("Empty.osu");
        cases["background"] = new() {
            ["Map.osu"] = Map(events: "0,0,\"bg.jpg\",0,0").Replace("Tags:synthetic","Tags:synthetic mappersguild"),
            ["bg.jpg"] = Bitmap(),
        };
        foreach (var (width, height) in new[] { (1023, 640), (1024, 640), (2561, 1440) })
            cases[$"background-{width}"] = new() {
                ["Map.osu"] = Map(events: "0,0,\"bg.png\",0,0"), ["bg.png"] = Png(width, height),
            };
        cases["video-spread"] = new() {
            ["Easy.osu"] = Map(name: "Easy", events: "Video,0,\"first.mp4\""),
            ["Hard.osu"] = Map(name: "Hard", events: "Video,0,\"second.mp4\""),
        };
        cases["settings-spread"] = new() {
            ["Easy.osu"] = Map(name: "Easy"),
            ["Hard.osu"] = Map(name: "Hard", objects: "256,192,84000,1,8,0:0:0:0:")
                .Replace("Countdown: 0","Countdown: 1").Replace("PreviewTime: 84000","PreviewTime: 80000"),
        };
        Add("reference-diff", Map(name: "_hs_"));
        Add("metadata", Map(title: "夜 (TV Version)", name: "試験"));
        Add("metadata-control", Map(title: "Night (TV Size)").Replace("Tags:synthetic", "Tags:rock english"));
        Add("settings", Map().Replace("SliderTickRate:1","SliderTickRate:1.25")
            .Replace("OverallDifficulty:6","OverallDifficulty:6.123")
            .Replace("PreviewTime: 84000", "PreviewTime: -1")
            .Replace("[TimingPoints]", "[Colours]\nCombo1 : 5,5,5\n\n[TimingPoints]"));
        Add("red-line", Map("84010,400,4,2,0,60,1,0"));
        Add("red-line-control", Map("84500,400,4,2,0,60,1,0"));
        Add("no-nodes", Map(objects: "256,192,84000,2,0,B,1,50"));
        Add("many-nodes", Map(objects: "256,192,84000,2,0,L" + string.Concat(Enumerable.Repeat("|257:192",20)) + ",1,1"));

        Add("mania-chord", Pattern(3, "4K Normal", "64,192,1000,1,8\n192,192,1000,1,8\n320,192,1000,1,0"));
        cases["mania-spread"] = new() {
            ["Easy.osu"] = Pattern(3, "4K Easy", beat.Replace(",1,0,", ",1,8,"))
                .Replace("OverallDifficulty:6","OverallDifficulty:10").Replace("HPDrainRate:5","HPDrainRate:10"),
            ["Hard.osu"] = Pattern(3, "4K Hard", beat),
        };
        var columns = string.Join('\n', Enumerable.Range(0, 24)
            .Select(i => $"{64 + (i % 4) * 128},192,{i * 400},1,0"));
        cases["mania-control"] = new() {
            ["Fixture - Afterimage (Mapper) [4K Easy].osu"] = Pattern(3, "4K Easy", columns),
            ["Fixture - Afterimage (Mapper) [4K Hard].osu"] = Pattern(3, "4K Hard", columns),
            ["normal-hitnormal.wav"] = Wave(256),
        };
        Add("stack", Pattern(0, "Easy", "100,192,0,1,0\n100,192,100,1,0\n105,192,200,1,0\n105,192,300,1,0"));
        Add("stack-zero", ((string)cases["stack"]["Map.osu"]).Replace("StackLeniency: 0.7","StackLeniency: 0"));
        Add("stack-hr", Pattern(0, "Easy", "100,192,0,1,0\n100,192,350,1,0"));
        Add("spacing", Pattern(0, "Easy", "100,192,0,1,0\n130,192,100,1,0\n160,192,200,1,0\n190,192,300,1,0\n490,192,400,1,0"));
        Add("slider-path", Pattern(0, "Normal", "200,192,0,1,0\n100,192,100,2,0,L|200:192,2,100\n100,192,2500,2,0,L|100:480|100:192,1,576"));
        Add("retraced", Pattern(0, "Hard", "100,192,500,2,0,B|300:192|300:192|100:192,1,400\n100,192,5000,2,0,B|300:192,1,200"));
        Add("burai", Pattern(0, "Hard", "100,100,500,2,0,B|220:260|220:260|100:100|100:100|220:260,1,600"));
        Add("reverse", Pattern(0, "Normal", "150,192,900,1,0\n100,192,1000,2,0,L|150:192,2,50"));
        foreach (int count in new[] { 5, 7 })
            Add($"slider-sequence-{count}", Pattern(0, "Normal", string.Join('\n', Enumerable.Range(0, count)
                .Select(i => $"100,192,{i*1000},2,0,L|200:192,1,100"))));

        foreach (int x in new[] { 200, 255, 260 })
            Add($"catch-edge-{x}", Pattern(2, "Salad", $"0,192,100,1,0\n{x},192,300,1,0\n0,192,500,1,0\n100,192,600,8,0,1000\n400,192,1100,1,0"));
        Add("platter", Pattern(2, "Platter", "0,192,0,1,0\n500,192,124,1,0\n0,192,249,1,0\n100,192,449,1,0"));
        Add("platter-control", Pattern(2, "Platter", beat));
        Add("rain", Pattern(2, "Rain", "0,192,100,1,0\n500,192,300,1,0\n0,192,505,1,0"));
        Add("rain-slider", Pattern(2, "Rain", "0,192,100,2,0,L|500:192,2,500", "50,-10,4,1,0,100,0,0"));
        Add("rain-slider-followup", cases["rain-slider"]["Map.osu"] + "0,192,2000,1,0\n");
        Add("taiko-bars", Pattern(1, "Kantan", "64,192,1599,1,0", "1595,-50,4,1,0,100,0,0\n2000,400,4,1,0,100,1,0"));
        // The pinned checks drop the sign of offsets. The later corrections flag
        // a final circle 1 ms early and an SV change 3 ms after the same barline.
        foreach (var (name, last, change) in new[] {
            ("taiko-barline-offsets", 3999, 4003), ("taiko-barline-control", 4000, 4000),
        })
            Add(name, Pattern(1, "Kantan", $"256,192,1000,1,0\n256,192,{last},1,0",
                $"{change},-50,4,2,0,60,0,0", Start));
        Add("taiko-spinner", Pattern(1, "Kantan", "64,192,100,1,0\n64,192,200,1,4\n64,192,300,1,0\n64,192,800,8,0,1800"));
        Add("taiko-spinner-close", Pattern(1, "Kantan", "64,192,700,1,0\n64,192,800,8,0,1800"));
        Add("taiko-rest", Pattern(1, "Kantan", string.Join('\n', Enumerable.Range(0,46)
            .Select(i => $"128,192,{i*400},1,0"))));
        cases["taiko-spread"] = new() {
            ["Kantan.osu"] = Map(mode: 1, name: "Kantan", events: "0,0,\"bg.jpg\",0,0"),
            ["Futsuu.osu"] = Map("134,-100,4,2,0,60,0,0", "0,500,4,2,0,60,1,9", mode: 1, name: "Futsuu",
                events: "0,0,\"bg.jpg\",5,0").Replace("SliderMultiplier:1.4","SliderMultiplier:2"),
            ["Muzukashii.osu"] = Map(mode: 1, name: "Muzukashii", events: "0,0,\"bg.jpg\",0,0")
                .Replace("SliderMultiplier:1.4","SliderMultiplier:1.5"),
        };
        cases["taiko-control"] = new() {
            ["Kantan.osu"] = Map(mode: 1, name: "Kantan")
                .Replace("HPDrainRate:5", "HPDrainRate:9").Replace("OverallDifficulty:6", "OverallDifficulty:3"),
            ["Futsuu.osu"] = Map(mode: 1, name: "Futsuu")
                .Replace("HPDrainRate:5", "HPDrainRate:8").Replace("OverallDifficulty:6", "OverallDifficulty:4"),
            ["Muzukashii.osu"] = Map(mode: 1, name: "Muzukashii")
                .Replace("HPDrainRate:5", "HPDrainRate:7").Replace("OverallDifficulty:6", "OverallDifficulty:5"),
        };
        cases["skins"] = new(cases["hybrid"]) {
            ["cursortrail.png"] = Bitmap(), ["taikobigcircle.png"] = Bitmap(),
            ["fruit-apple.png"] = Bitmap(), ["mania-hit300-1.jpg"] = Bitmap(),
        };
    }
}
