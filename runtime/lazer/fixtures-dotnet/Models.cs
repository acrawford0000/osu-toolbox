// Test-only projection of the schema at ppy/osu 670af667, version 53.
// Keep the storage names, link types and indexes used by the game. Extra
// fields exercise skipping columns of unrelated types during extraction.
using Realms;

public class Score : RealmObject
{
    [PrimaryKey] public Guid ID { get; set; }
    public Beatmap? BeatmapInfo { get; set; }
    public string ClientVersion { get; set; } = "synthetic";
    [Indexed] public string BeatmapHash { get; set; } = "";
    public Ruleset Ruleset { get; set; } = null!;
    public IList<RealmNamedFileUsage> Files { get; } = null!;
    public string Hash { get; set; } = "";
    public bool DeletePending { get; set; }
    public long TotalScore { get; set; }
    public long TotalScoreWithoutMods { get; set; }
    public int TotalScoreVersion { get; set; }
    public long? LegacyTotalScore { get; set; }
    public bool BackgroundReprocessingFailed { get; set; }
    public int MaxCombo { get; set; }
    public double Accuracy { get; set; }
    public DateTimeOffset Date { get; set; }
    public double? PP { get; set; }
    [Indexed] public long OnlineID { get; set; }
    [Indexed] public long LegacyOnlineID { get; set; }
    public RealmUser User { get; set; } = null!;
    public string Mods { get; set; } = "";
    public string Statistics { get; set; } = "";
    public string MaximumStatistics { get; set; } = "";
    public IList<int> Pauses { get; } = null!;
    public int Rank { get; set; }
    public int Combo { get; set; }
    public bool IsLegacyScore { get; set; }
}

public class Ruleset : RealmObject
{
    [PrimaryKey] public string ShortName { get; set; } = "";
    [Indexed] public int OnlineID { get; set; }
}

public class RealmUser : EmbeddedObject
{
    public int OnlineID { get; set; }
    public string Username { get; set; } = "";
    public string CountryCode { get; set; } = "XX";
}

[MapTo("File")]
public class RealmFile : RealmObject
{
    [PrimaryKey] public string Hash { get; set; } = "";
    [Backlink(nameof(RealmNamedFileUsage.File))]
    public IQueryable<RealmNamedFileUsage> Usages { get; } = null!;
}

public class RealmNamedFileUsage : EmbeddedObject
{
    public RealmFile File { get; set; } = null!;
    public string Filename { get; set; } = "";
}

public class BeatmapSet : RealmObject
{
    [PrimaryKey] public Guid ID { get; set; }
    [Indexed] public int OnlineID { get; set; }
    public DateTimeOffset DateAdded { get; set; }
    public DateTimeOffset? DateRanked { get; set; }
    public IList<Beatmap> Beatmaps { get; } = null!;
    public IList<RealmNamedFileUsage> Files { get; } = null!;
    public bool DeletePending { get; set; }
}

public class Beatmap : RealmObject
{
    [PrimaryKey] public Guid ID { get; set; }
    public string DifficultyName { get; set; } = "";
    public Ruleset Ruleset { get; set; } = null!;
    public BeatmapMetadata Metadata { get; set; } = null!;
    [Backlink(nameof(Score.BeatmapInfo))]
    public IQueryable<Score> Scores { get; } = null!;
    public BeatmapSet? BeatmapSet { get; set; }
    [Indexed] public int OnlineID { get; set; }
    public double BPM { get; set; }
    public string Hash { get; set; } = "";
    public double StarRating { get; set; }
    [Indexed] public string MD5Hash { get; set; } = "";
    public DateTimeOffset? LastPlayed { get; set; }
}

public class BeatmapMetadata : RealmObject
{
    public string Title { get; set; } = "";
    public string TitleUnicode { get; set; } = "";
    public string Artist { get; set; } = "";
    public string ArtistUnicode { get; set; } = "";
    public RealmUser Author { get; set; } = null!;
    public string Tags { get; set; } = "";
    public IList<string> UserTags { get; } = null!;
    public string AudioFile { get; set; } = "";
    public string BackgroundFile { get; set; } = "";
}

public class BeatmapCollection : RealmObject
{
    [PrimaryKey] public Guid ID { get; set; }
    public string Name { get; set; } = "";
    public IList<string> BeatmapMD5Hashes { get; } = null!;
    public DateTimeOffset LastModified { get; set; }
}
