# 0001 — Mail attachments are documents

- Status: accepted
- Date: 2026-11-26

## Context

Scans, uploaded files and mail attachments all need the same things: content, a media type, texts for search, a place in rooms and views, rendering and unpacking. A separate attachment type would need all of this a second time.

## Decision

1. The attachment type of the mail module extends `dms:Document` and is a part of its mail.
2. An attachment therefore inherits content, texts, title, file name and references, and appears in the work lists of renderers like any other document.
3. The mail itself is a document too: the mail type extends `dms:Document` and declares its own content type (`message/rfc822`). Mails never appear in the renderers' work lists, and `render` refuses them (`dms.render_mail`); the mail module writes their texts.

## Alternatives considered

- **A type the attachment brings along instead of extending:** two type parts on one object, and a file dropped into the attachments folder would not fill the document's title.
- **Plain references from the mail to documents:** the attachment would lose being a part of its mail: it would not be deleted or moved with it.

## Consequences

One import chain serves every source of files. Changes to `dms:Document` reach attachments too, so they need agreement with the mail module. Mails are documents but are not rendered by this module (`dms.render_mail`): the mail module writes their texts.
