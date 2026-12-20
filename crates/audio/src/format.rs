//! The sound formats the engine reads (07 §2.1, 09 line 599) and their recognition by content, never by name alone.

/// A sound file's container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Format {
    /// RIFF WAVE.
    Wav,
    /// AIFF.
    Aiff,
    /// AIFF-C.
    Aifc,
    /// Sun/NeXT `.snd`.
    Au,
    /// MPEG-1/2 Layer III.
    Mp3,
    /// MPEG-4 audio (AAC).
    M4a,
    /// FLAC.
    Flac,
    /// Ogg (Vorbis).
    Ogg,
}

impl Format {
    /// The name answered as `format` (`sound.asset.probe`, 10 §4.16 `info`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Aiff => "aiff",
            Self::Aifc => "aiff-c",
            Self::Au => "au",
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Flac => "flac",
            Self::Ogg => "ogg",
        }
    }

    /// The IANA media type stored in the asset record.
    #[must_use]
    pub fn media_type(self) -> &'static str {
        match self {
            Self::Wav => "audio/wav",
            Self::Aiff | Self::Aifc => "audio/aiff",
            Self::Au => "audio/basic",
            Self::Mp3 => "audio/mpeg",
            Self::M4a => "audio/mp4",
            Self::Flac => "audio/flac",
            Self::Ogg => "audio/ogg",
        }
    }

    /// The extension of the package entry `media/<assetId>.<ext>` (MED-01).
    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Aiff => "aiff",
            Self::Aifc => "aifc",
            Self::Au => "au",
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Flac => "flac",
            Self::Ogg => "ogg",
        }
    }

    /// The decoder's extension hint.
    pub(crate) fn hint(self) -> &'static str {
        match self {
            Self::Aifc => "aiff",
            other => other.extension(),
        }
    }

    /// Whether the samples are stored uncompressed (only those answer a bit depth).
    #[must_use]
    pub fn uncompressed(self) -> bool {
        matches!(self, Self::Wav | Self::Aiff | Self::Aifc | Self::Au)
    }

    /// The format of a file by its first bytes; `None` when it is none of 07's sound formats.
    #[must_use]
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        let at = |o: usize, tag: &[u8]| bytes.get(o..o + tag.len()) == Some(tag);
        if at(0, b"RIFF") && at(8, b"WAVE") || at(0, b"RF64") && at(8, b"WAVE") {
            return Some(Self::Wav);
        }
        if at(0, b"FORM") && at(8, b"AIFF") {
            return Some(Self::Aiff);
        }
        if at(0, b"FORM") && at(8, b"AIFC") {
            return Some(Self::Aifc);
        }
        if at(0, b".snd") {
            return Some(Self::Au);
        }
        if at(0, b"fLaC") {
            return Some(Self::Flac);
        }
        if at(0, b"OggS") {
            return Some(Self::Ogg);
        }
        if at(4, b"ftyp") {
            return Some(Self::M4a);
        }
        if at(0, b"ID3") {
            return Some(Self::Mp3);
        }
        // An MPEG audio frame header: 11 sync bits, a layer other than "reserved", Layer III.
        match bytes {
            [0xFF, b, ..] if b & 0xE0 == 0xE0 && (b >> 1) & 0x03 == 0x01 => Some(Self::Mp3),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Format;

    #[test]
    fn sniffing_reads_the_content_not_the_name() {
        assert_eq!(Format::sniff(b"RIFF\0\0\0\0WAVEfmt "), Some(Format::Wav));
        assert_eq!(Format::sniff(b"FORM\0\0\0\0AIFC"), Some(Format::Aifc));
        assert_eq!(Format::sniff(b".snd\0\0\0\x18"), Some(Format::Au));
        assert_eq!(Format::sniff(&[0xFF, 0xFB, 0x90, 0x00]), Some(Format::Mp3));
        assert_eq!(Format::sniff(b"\0\0\0\x20ftypM4A "), Some(Format::M4a));
        assert_eq!(Format::sniff(b"GIF89a"), None);
        assert_eq!(Format::sniff(b""), None);
    }
}
