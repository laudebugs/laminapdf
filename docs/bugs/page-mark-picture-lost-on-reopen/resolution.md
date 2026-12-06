# Resolution: a picture watermark's picture was lost when the file was reopened

[Diagnosis](detail.md).

## The fix

A watermark or background that shows a picture now keeps the file it was made from (the JPEG or PNG, as given) in one stream that every page's mark names as `/Picture` in its page piece. `page_mark_picture` (`pageMarkPicture` in the SDK) reads it back. When Edit opens a picture mark that this session doesn't have the picture of, the dialog reads the file's copy, shows it, and adds the bytes to the document under the hash the mark names, so an update that keeps the picture finds it.

An update replaces the stream with the new picture's; a refused update leaves the old one.

## How it was checked

- Tests in `laminapdf-ops`: the file comes back after a save and reopen; a text mark has none; an update that changes the picture keeps the new file; a refused update keeps the old one.
- The page marks dialog, in the web reader with a real picture, saved and reopened (see the PR).

## Left for later

- **The cost.** A PNG is stored twice, as the decoded image and as the file. A picture mark added before this change has no copy, so editing it asks for the picture as before.
- **A font given by its bytes** (the second half of the issue) is not part of this fix: a mark names such a font by the hash of its bytes, and mapping that back to the dialog's font list needs the choice stored with the mark.
- **The desktop reader** does not read the picture back yet: its engine client has no `pageMarkPicture`, and the dialog asks again there, as before.
