//! Whether a cloud drive really carries our files away. One that is full takes them without a word and uploads none, but it
//! still tells the others what was deleted.

use std::path::Path;

/// How far a file got that we put into a folder.
#[derive(Clone, Debug, PartialEq)]
pub enum Upload {
    Arrived,
    Waits,
    /// The system says why.
    Refused(String),
}

/// Nothing if nobody can tell: no cloud drive looks after the folder, or it does not say.
#[cfg(target_os = "macos")]
pub fn upload(file: &Path) -> Option<Upload> {
    use objc2::runtime::AnyObject;
    use objc2_foundation::{
        NSError, NSNumber, NSString, NSURL, NSURLIsUbiquitousItemKey, NSURLResourceKey,
        NSURLUbiquitousItemIsUploadedKey, NSURLUbiquitousItemUploadingErrorKey,
    };
    let url = NSURL::fileURLWithPath(&NSString::from_str(file.to_str()?));
    let ask = |key: &NSURLResourceKey| {
        let mut answer: Option<objc2::rc::Retained<AnyObject>> = None;
        // SAFETY: the types are checked below.
        unsafe { url.getResourceValue_forKey_error(&mut answer, key) }.ok()?;
        answer
    };
    let is = |key| ask(key).and_then(|answer| Some(answer.downcast::<NSNumber>().ok()?.as_bool()));
    // SAFETY: these are names that the system has.
    let (in_cloud, error, uploaded) =
        unsafe { (NSURLIsUbiquitousItemKey, NSURLUbiquitousItemUploadingErrorKey, NSURLUbiquitousItemIsUploadedKey) };
    is(in_cloud).filter(|is| *is)?;
    if let Some(error) = ask(error).and_then(|error| error.downcast::<NSError>().ok()) {
        return Some(Upload::Refused(error.localizedDescription().to_string()));
    }
    Some(if is(uploaded)? { Upload::Arrived } else { Upload::Waits })
}

/// Other systems have no question for all cloud drives.
#[cfg(not(target_os = "macos"))]
pub fn upload(_: &Path) -> Option<Upload> {
    None
}
