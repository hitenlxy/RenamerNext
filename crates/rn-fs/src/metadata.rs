//! Dates, sizes, EXIF, ID3 and the dimensions of pictures.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::time::SystemTime;

use id3::TagLike;
use jiff::ZonedDateTime;
use jiff::civil::DateTime;
use rn_core::{ExifData, Id3Data, MetaNeeds, Metadata};

use crate::path::verbatim_path;
use crate::scan::FileItem;

fn local_time(time: SystemTime) -> Option<DateTime> {
    ZonedDateTime::try_from(time).ok().map(|t| t.datetime())
}

/// Reads what `needs` asks for. Unreadable or absent tags are simply `None`;
/// content of links and cloud-only files is never opened.
pub fn read_metadata(item: &FileItem, needs: MetaNeeds) -> Metadata {
    let mut meta = Metadata {
        size: item.size,
        modified: item.modified.and_then(local_time),
        created: item.created.and_then(local_time),
        exif: None,
        id3: None,
        image: None,
    };
    if item.is_dir || item.is_link || item.is_cloud_only() {
        return meta;
    }
    let open = || -> Option<BufReader<File>> {
        let file = File::open(verbatim_path(&item.path).ok()?).ok()?;
        Some(BufReader::new(file))
    };
    if needs.exif {
        meta.exif = open().and_then(read_exif);
    }
    if needs.id3 {
        meta.id3 = open().and_then(read_id3);
    }
    if needs.image {
        meta.image = open().and_then(read_image_size);
    }
    meta
}

/// Only the header is read. The size is that of the stored picture, before any
/// rotation the camera asks for.
fn read_image_size(reader: BufReader<File>) -> Option<(u32, u32)> {
    let size = imagesize::reader_size(reader).ok()?;
    Some((
        u32::try_from(size.width).ok()?,
        u32::try_from(size.height).ok()?,
    ))
}

fn read_exif(mut reader: BufReader<File>) -> Option<ExifData> {
    let parsed = exif::Reader::new().read_from_container(&mut reader).ok()?;
    let field = |tag| parsed.get_field(tag, exif::In::PRIMARY);
    let text = |tag| -> Option<String> {
        match &field(tag)?.value {
            exif::Value::Ascii(parts) => {
                let value = String::from_utf8_lossy(parts.first()?);
                let value = value.trim_matches('\0').trim();
                (!value.is_empty()).then(|| value.to_string())
            }
            _ => None,
        }
    };
    let date = |tag| -> Option<DateTime> {
        match &field(tag)?.value {
            exif::Value::Ascii(parts) => {
                let d = exif::DateTime::from_ascii(parts.first()?).ok()?;
                DateTime::new(
                    i16::try_from(d.year).ok()?,
                    i8::try_from(d.month).ok()?,
                    i8::try_from(d.day).ok()?,
                    i8::try_from(d.hour).ok()?,
                    i8::try_from(d.minute).ok()?,
                    i8::try_from(d.second).ok()?,
                    0,
                )
                .ok()
            }
            _ => None,
        }
    };
    let number = |tag| field(tag).and_then(|f| f.value.get_uint(0));
    Some(ExifData {
        taken: date(exif::Tag::DateTimeOriginal).or_else(|| date(exif::Tag::DateTime)),
        make: text(exif::Tag::Make),
        model: text(exif::Tag::Model),
        width: number(exif::Tag::PixelXDimension).or_else(|| number(exif::Tag::ImageWidth)),
        height: number(exif::Tag::PixelYDimension).or_else(|| number(exif::Tag::ImageLength)),
    })
}

fn read_id3(mut reader: BufReader<File>) -> Option<Id3Data> {
    let tag = match id3::Tag::read_from2(&mut reader) {
        Ok(tag) => tag,
        Err(_) => {
            reader.seek(SeekFrom::Start(0)).ok()?;
            return read_id3v1(reader);
        }
    };
    let owned = |value: Option<&str>| {
        value
            .map(|v| v.trim_matches('\0').trim().to_string())
            .filter(|v| !v.is_empty())
    };
    Some(Id3Data {
        title: owned(tag.title()),
        artist: owned(tag.artist()),
        album: owned(tag.album()),
        album_artist: owned(tag.album_artist()),
        genre: owned(tag.genre_parsed().as_deref()),
        track: tag.track(),
        year: tag.year().or_else(|| tag.date_recorded().map(|d| d.year)),
    })
}

/// ID3v1: a fixed 128-byte block at the end of the file. Only plain ASCII or
/// UTF-8 text is accepted, because the block does not say which code page it uses.
fn read_id3v1(mut reader: BufReader<File>) -> Option<Id3Data> {
    reader.seek(SeekFrom::End(-128)).ok()?;
    let mut block = [0u8; 128];
    reader.read_exact(&mut block).ok()?;
    if &block[..3] != b"TAG" {
        return None;
    }
    let text = |range: std::ops::Range<usize>| {
        let raw = &block[range];
        let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
        std::str::from_utf8(&raw[..end])
            .ok()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    Some(Id3Data {
        title: text(3..33),
        artist: text(33..63),
        album: text(63..93),
        album_artist: None,
        genre: None,
        track: (block[125] == 0 && block[126] != 0).then(|| u32::from(block[126])),
        year: text(93..97).and_then(|y| y.parse().ok()),
    })
}
