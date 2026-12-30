use jiff::civil::DateTime;

/// Which expensive metadata sources a pipeline actually reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MetaNeeds {
    pub exif: bool,
    pub id3: bool,
    /// Width and height of a picture.
    pub image: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExifData {
    pub taken: Option<DateTime>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Id3Data {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub track: Option<u32>,
    pub year: Option<i32>,
}

/// Facts about one item that rules may refer to. Times are local.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadata {
    pub size: u64,
    pub modified: Option<DateTime>,
    pub created: Option<DateTime>,
    pub exif: Option<ExifData>,
    pub id3: Option<Id3Data>,
    pub image: Option<(u32, u32)>,
}
