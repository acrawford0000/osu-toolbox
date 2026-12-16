using System.Security.Cryptography;
using System.Text;
using Realms;

bool store = args.LastOrDefault() == "--store";
if (store) args = args[..^1];
if (args.Length is < 1 or > 3 || string.IsNullOrWhiteSpace(args[0]))
    throw new ArgumentException("Usage: Fixture OUTPUT_DIR [MAP_COUNT [SCORE_COUNT]] [--store]");
// The final transaction removes six maps and three scores.
int maps = args.Length >= 2 ? int.Parse(args[1]) : 634;
if (maps is < 634 or > 100_000 || maps % 2 != 0)
    throw new ArgumentOutOfRangeException(nameof(maps), "Use an even count from 634 through 100000.");
int scores = args.Length == 3 ? int.Parse(args[2]) : maps + 3;
if (scores < 637 || scores > maps + 3)
    throw new ArgumentOutOfRangeException(nameof(scores), "Use at least 637 and at most MAP_COUNT + 3.");
int sets = maps / 2 + 3;
var folder = Path.GetFullPath(args[0]);
if (Path.Exists(folder)) throw new IOException("Use a new scratch directory.");
Directory.CreateDirectory(folder);
var config = new RealmConfiguration(Path.Combine(folder, "client.realm")) { SchemaVersion = 53 };
using var db = Realm.GetInstance(config);

static Guid Key(int group, int i) => Guid.Parse($"12345678-89ab-4def-800{group}-{i:x12}");
static string Digest(string value) => Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes(value)));
static RealmNamedFileUsage Usage(string name, string hash) =>
    new() { Filename = name, File = new RealmFile { Hash = hash } };
static DateTimeOffset Timestamp(int i) =>
    DateTimeOffset.FromUnixTimeMilliseconds(1735689600123 + i * 97001L).AddTicks(1234);

var rules = new[] { "osu", "taiko", "fruits", "mania", "custom" }
    .Select((name, i) => new Ruleset { ShortName = name, OnlineID = i }).ToArray();
db.Write(() => db.Add(rules));

string Store(string text)
{
    var hash = Digest(text);
    if (store)
    {
        var dir = Path.Combine(folder, "files", hash[..1], hash[..2]);
        Directory.CreateDirectory(dir);
        File.WriteAllBytes(Path.Combine(dir, hash), Encoding.UTF8.GetBytes(text));
    }
    return hash;
}

// Per-difficulty ruleset and metadata, a shared audio file, and real PP inputs.
static string BeatmapText(int j) =>
    $"osu file format v14\n[General]\nAudioFilename: track.mp3\nMode:{j % 4}\n" +
    $"[Metadata]\nTitle:Track {j / 2}\nArtist:Artist {j % 7}\nVersion:Level {j}\nCreator:Fixture\n" +
    "[Difficulty]\nOverallDifficulty:6\nCircleSize:4\nSliderMultiplier:1.4\n" +
    "[TimingPoints]\n0,500,4,2,1,50,1,0\n[HitObjects]\n" +
    string.Concat(Enumerable.Range(0, 100).Select(k =>
        $"{64 + (k % 4) * 128},{96 + (k % 3) * 96},{1000 + 500 * k},1,0,0:0:0:0:\n"));

void AddSet(int i)
{
    var set = db.Add(new BeatmapSet { ID = Key(1, i), OnlineID = i, DateAdded = Timestamp(i) });
    // A multi-leaf list whose matched files are near the end.
    if (i == 0)
        for (int n = 0; n < 300; n++)
            set.Files.Add(Usage($"extra-{n}.wav", Digest($"extra-{n}")));
    set.Files.Add(Usage(@"audio\track.mp3", store ? Store($"OggSaudio-{i}") : Digest($"audio-{i}")));
    set.Files.Add(Usage("COVER.JPG", Store($"cover-{i}")));
    for (int j = 2 * i; j < 2 * i + 2; j++)
    {
        var mode = rules[j % 29 == 28 ? 4 : j % 4];
        var id = j == 5 ? 4 : j;
        var text = store ? BeatmapText(id) : $"map-{id}";
        var hash = Store(text);
        var md5 = store ? Convert.ToHexStringLower(MD5.HashData(Encoding.UTF8.GetBytes(text))) : hash[..32];
        var map = db.Add(new Beatmap
        {
            ID = Key(2, j), OnlineID = j, Hash = hash, MD5Hash = j % 19 == 18 ? "" : md5,
            BeatmapSet = set, Ruleset = mode, DifficultyName = j % 2 == 0 ? "Normal" : "Hard",
            Metadata = new BeatmapMetadata
            {
                Title = $"  Track {i} ", TitleUnicode = i % 2 == 0 ? $" 曲 {i} 🎵 " : "",
                Artist = $" Artist {i % 7} ", ArtistUnicode = i % 3 == 0 ? " 作曲家 " : " ",
                Author = new RealmUser { Username = $"Mapper {i}", OnlineID = i + 10 },
                AudioFile = i % 7 == 6 ? "" : "Audio/Track.mp3",
                BackgroundFile = i % 11 == 10 ? "absent.jpg" : "cover.jpg"
            }
        });
        set.Beatmaps.Add(map);
        if (j != 5) set.Files.Add(Usage($"map-{j}.osu", hash));
        if (j >= scores + 3) continue;

        var score = db.Add(new Score
        {
            ID = Key(3, j), Date = Timestamp(j), Ruleset = mode,
            BeatmapHash = j % 23 == 22 ? Digest($"missing-{j}") : hash,
            BeatmapInfo = j % 5 == 0 ? null : map,
            DeletePending = j % 17 == 16, Accuracy = (9000 + j % 1001) / 10000.0,
            IsLegacyScore = j % 3 == 0, LegacyTotalScore = j % 3 == 0 ? 800000 + j : null,
            MaxCombo = 80 + j % 20, TotalScore = 900000 + j,
            OnlineID = j % 7 == 0 ? -1 : 5_000_000_000L + j, LegacyOnlineID = j % 3 == 0 ? j + 100 : -1,
            User = new RealmUser { OnlineID = j % 13 == 12 ? 1 : 42, Username = j % 13 == 12 ? "" : "Player α" },
            Statistics = j % 4 == 0 ? """{"Great":97,"Good":3}""" : """{"great":97,"ok":3}""",
            MaximumStatistics = j % 2 == 0 ? """{"great":100,"slider_tail_hit":10}""" : "",
            Mods = j % 2 == 0 ? """[{"acronym":"DT","settings":{"speed_change":1.2}}]""" : ""
        });
        if (j % 6 == 2) score.Files.Add(Usage("readme.txt", Digest($"readme-{j}")));
        if (j % 9 != 8) score.Files.Add(Usage("replay.OSR", Digest($"replay-{j}")));
    }
}

for (int start = 0; start < sets; start += 500)
    db.Write(() =>
    {
        for (int i = start; i < Math.Min(sets, start + 500); i++)
            AddSet(i);
    });

db.Write(() =>
{
    for (int i = 0; i < 300; i++)
    {
        var row = db.Add(new BeatmapCollection
        {
            ID = Key(4, i), Name = i < 2 ? "練習 🎵" : $"List {i}", LastModified = Timestamp(i)
        });
        if (i == 0)
            for (int j = 0; j < 10_001; j++)
                row.BeatmapMD5Hashes.Add(Digest($"map-{j % 600}")[..32]);
    }
});

// Make object keys diverge from row positions in several tables and clusters.
db.Write(() =>
{
    foreach (int i in new[] { 11, 127, 257 })
    {
        var set = db.Find<BeatmapSet>(Key(1, i))!;
        var audio = set.Files[0].File;
        db.Remove(db.Find<Score>(Key(3, i * 2))!);
        db.Remove(db.Find<BeatmapCollection>(Key(4, i))!);
        foreach (var map in set.Beatmaps.ToArray())
        {
            db.Remove(map.Metadata);
            db.Remove(map);
        }
        db.Remove(set);
        db.Remove(audio);
    }
});

if (db.All<Beatmap>().Count() != maps || db.All<Score>().Count() != scores)
    throw new InvalidOperationException("Generated row counts do not match the requested sizes.");
Console.WriteLine($"Created {maps} beatmaps, {scores} scores and {db.All<BeatmapCollection>().Count()} collections.");
