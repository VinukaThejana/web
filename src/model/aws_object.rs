use crate::util::IMG_EXTENSIONS;
use aws_sdk_s3::types::Object;
use aws_smithy_types::date_time::Format::DateTime;

/// An object in the R2 bucket, as listed.
pub struct AwsObject {
    pub path: String,
    pub modified: String,
    pub size: usize,
}

impl From<&Object> for AwsObject {
    fn from(value: &Object) -> Self {
        Self {
            path: value.key().unwrap_or_default().to_string(),
            modified: value
                .last_modified()
                .and_then(|date| date.fmt(DateTime).ok())
                .unwrap_or_else(|| "Unknown".to_string()),
            size: usize::try_from(value.size().unwrap_or_default()).unwrap_or_default(),
        }
    }
}

impl AwsObject {
    /// Whether the key ends in an image extension, so the object can be shown
    /// as a thumbnail.
    pub fn is_image(&self) -> bool {
        let path = self.path.to_lowercase();
        IMG_EXTENSIONS.iter().any(|ext| path.ends_with(ext))
    }

    /// The size for people, e.g. `512 B`, `12.3 KB`, `4.0 MB`.
    pub fn size_label(&self) -> String {
        const KB: f64 = 1024.0;
        let bytes = self.size as f64;
        if bytes < KB {
            format!("{} B", self.size)
        } else if bytes < KB * KB {
            format!("{:.1} KB", bytes / KB)
        } else {
            format!("{:.1} MB", bytes / (KB * KB))
        }
    }

    /// The last-modified date as `YYYY-MM-DD` (the listing gives RFC 3339).
    pub fn modified_day(&self) -> &str {
        self.modified.get(..10).unwrap_or(&self.modified)
    }
}
