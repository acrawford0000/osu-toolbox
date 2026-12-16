// Original synthetic data for regression probes. No game client or media inputs.
static partial class Fixtures
{
    const string Green = "84375,-100,4,2,0,60,0,0";
    const string Fast = "84375,-50,4,2,0,80,0,0";
    const string Red = "84375,500,4,2,0,60,1,0";
    const string Start = "0,500,4,2,0,60,1,0";

    static string Map(string extra = "", string start = Start, string objects = "", int mode = 0,
                      string name = "Insane", string events = "", string title = "Afterimage")
    {
        var lines = new List<string>
        {
            "osu file format v14", "",
            "[General]", "AudioFilename: song.mp3", "AudioLeadIn: 0", "PreviewTime: 84000",
            "Countdown: 0", "SampleSet: Soft", "StackLeniency: 0.7", $"Mode: {mode}",
            "LetterboxInBreaks: 0", "WidescreenStoryboard: 1", "",
            "[Editor]", "DistanceSpacing: 1", "BeatDivisor: 4", "GridSize: 4", "TimelineZoom: 1", "",
            "[Metadata]", $"Title:{title}", $"TitleUnicode:{title}", "Artist:Fixture",
            "ArtistUnicode:Fixture", "Creator:Mapper", $"Version:{name}", "Source:", "Tags:synthetic",
            "BeatmapID:0", "BeatmapSetID:-1", "",
            "[Difficulty]", "HPDrainRate:5", "CircleSize:4", "OverallDifficulty:6", "ApproachRate:8",
            "SliderMultiplier:1.4", "SliderTickRate:1", "",
            "[TimingPoints]", start, extra,
            "", "[Events]", events, "", "[HitObjects]",
            "128,96,52000,5,0,0:0:0:0:", "192,160,80000,1,0,0:0:0:0:",
            objects.Length > 0 ? objects : "256,192,84000,1,0,0:0:0:0:",
            "320,160,85000,1,0,0:0:0:0:", "384,96,86000,1,0,0:0:0:0:", "",
        };
        return string.Join('\n', lines);
    }

    public static SortedDictionary<string, Dictionary<string,object>> Create()
    {
        var cases = new SortedDictionary<string, Dictionary<string,object>>(StringComparer.Ordinal);
        void Add(string key, string body) => cases.Add(key, new() { ["Map.osu"] = body });
        Add("clean", Map());
        Add("same-green", Map($"{Green}\n{Green}"));
        Add("green-volume", Map($"{Green}\n84375,-100,4,2,0,80,0,0"));
        Add("green-velocity-volume", Map($"{Green}\n{Fast}"));
        Add("same-red", Map($"{Red}\n{Red}"));
        Add("mixed-control", Map($"{Red}\n{Green}"));
        Add("mixed-conflict", Map($"{Red}\n{Fast}"));
        Add("mixed-reversed", Map($"{Fast}\n{Red}"));
        Add("mixed-kiai", Map($"{Red}\n84375,-100,4,2,0,60,0,1"));
        Add("mixed-bank", Map($"{Red}\n84375,-100,4,3,2,60,0,0"));
        Add("triple", Map($"{Green}\n{Green}\n{Fast}"));
        Add("triple-mixed", Map($"{Green}\n{Red}\n{Fast}"));
        Add("separate-one", Map($"{Green}\n84376,-100,4,2,0,60,0,0"));
        Add("separate-fraction", Map($"{Green}\n84375.0005,-100,4,2,0,60,0,0"));
        Add("decimal-time", Map("84375.9,-100,4,2,0,60,0,0\n84375.9,-100,4,2,0,60,0,0"));
        Add("volume", Map("82000,-100,4,2,0,4,0,0\n82500,-100,4,2,0,5,0,0\n83000,-100,4,2,0,100,0,0\n83500,-100,4,2,0,101,0,0"));
        Add("first-kiai", Map(start: "0,500,4,2,0,60,1,1"));
        Add("first-green", Map("500,500,4,2,0,60,1,0", "-100,-100,4,2,0,60,0,0"));
        Add("no-timing", Map(start: ""));
        Add("malformed-timing", Map("broken,green,line"));
        Add("malformed-object", Map(objects: "broken,object"));
        Add("empty", "");
        Add("missing-sample", Map(objects: "256,192,84000,1,0,0:0:0:0:missing.wav"));
        Add("breaks", Map(events: "2,52500,53149\n2,82000,82650"));
        Add("overlap", Map(objects: "256,192,84000,1,0,0:0:0:0:\n256,192,84000,1,0,0:0:0:0:"));
        foreach (string artist in new[] { "NOMA", "NOMAD", "DJ'TEKINA//SOMETHING" })
            Add("artist-" + (artist.StartsWith("DJ") ? "dj" : artist), Map().Replace("Fixture", artist));
        Add("marker-case", Map().Replace("Fixture", "A Feat. B VS C (cv: D)"));
        Add("marker-space", Map().Replace("Fixture", "A(CV:B)feat.C,D&E"));
        Add("guest", Map(name: "Guest's Insane"));
        cases["resources"] = new()
        {
            ["Easy.osu"] = Map(name: "Easy", events: "Video,0,\"video.mp4\"\nSprite,Foreground,Centre,\"missing.png\",320,240\n F,0,0,500,0,1"),
            ["Hard.osu"] = Map(name: "Hard", events: "Video,123,\"video.mp4\"\nSprite,Overlay,Centre,\"overlay.jpg\",320,240\n F,0,0,500,0,1"),
        };
        foreach (int ms in new[] { 19, 20, 29, 30 })
            Add($"mania-hold-{ms}", Map(mode: 3, name: "4K Normal",
                objects: $"64,192,84000,128,0,{84000 + ms}:0:0:0:0:"));
        Add("mania-samples", Map(mode: 3, name: "4K Normal",
            objects: "64,192,84000,1,2,1:1:3:0:\n192,192,84000,1,0,0:0:0:0:custom.wav"));
        Add("spinner-short", Map(name: "Easy", objects: "256,192,84000,8,0,84019,0:0:0:0:"));
        Add("slider-short", Map(name: "Easy", objects: "256,192,84000,2,0,L|264:192,3,8,0|0|0|0,0:0|0:0|0:0|0:0,0:0:0:0:"));
        Add("catch-jumps", Map(mode: 2, name: "Platter", objects: string.Join('\n', Enumerable.Range(0, 12)
            .Select(i => $"{6 + (i % 2) * 500},192,{82000 + 200 * i},1,0,0:0:0:0:"))));
        Add("taiko-finishers", Map("82000,-100,4,2,0,60,0,1\n82500,-100,4,2,0,60,0,0\n83000,-100,4,2,0,60,0,1",
            mode: 1, name: "Kantan", objects: string.Join('\n', Enumerable.Range(0, 18)
            .Select(i => $"256,192,{82000 + 100 * i},1,{(i % 2 == 0 ? 4 : 2)},0:0:0:0:"))));
        foreach (int offset in new[] { -2, -1, 1, 2 })
            Add($"snap-{(offset < 0 ? "early" : "late")}-{Math.Abs(offset)}",
                Map(objects: $"256,192,{84000 + offset},1,0,0:0:0:0:"));
        foreach (int offset in new[] { 1, 5, 6 })
            Add($"before-line-{offset}", Map($"{84000 + offset},-50,4,2,0,60,0,0",
                objects: "256,192,84000,2,0,L|396:192,1,140,0|0,0:0|0:0,0:0:0:0:"));
        foreach (int offset in new[] { 1, 5, 9, 10 })
            Add($"kiai-{offset}", Map($"{84000 + offset},-100,4,2,0,60,0,1\n84501,-100,4,2,0,60,0,0"));
        cases["hybrid"] = new()
        {
            ["Standard.osu"] = Map(name: "Hard"),
            ["Taiko.osu"] = Map("84005,-50,4,2,0,60,0,1", mode: 1, name: "Oni"),
            ["Catch.osu"] = Map(mode: 2, name: "Cup"),
            ["Mania.osu"] = Map("84001,-50,4,2,0,60,0,0", mode: 3, name: "4K Normal"),
        };
        cases["spread"] = new()
        {
            ["Easy.osu"] = Map(name: "Easy"),
            ["Hard.osu"] = Map(name: "Hard", start: "0,400,3,2,0,60,1,0"),
            ["Insane.osu"] = Map($"{Green}\n{Fast}", title: "Another Title"),
        };
        cases["hybrid-bpm"] = new()
        {
            ["Standard.osu"] = Map(name: "Easy"),
            ["Mania.osu"] = Map("82000,400,4,2,0,60,1,0\n83500,500,4,2,0,60,1,0", mode: 3, name: "4K Normal"),
        };
        cases["snap-spread"] = new()
        {
            ["Hard.osu"] = Map(name:"Hard", objects:"256,192,84083,1,0,0:0:0:0:"),
            ["Insane.osu"] = Map(objects:"256,192,84125,1,0,0:0:0:0:"),
        };
        Add("score-overflow", Map() + string.Join('\n', Enumerable.Range(1, 10000)
            .Select(i => $"{128 + i % 3 * 64},192,{86000 + i * 250},1,0,0:0:0:0:")) + "\n");
        AddFamilies(cases);
        return cases;
    }
}
