# Katna Mail, English: reading pane.
# Guide: i18n/README.md. Keep ids stable; change the text freely.
# In plural forms, write { $count } rather than the digit, so languages
# with their own digits show them.

## Reading pane: toolbar

reader-close = Close
reader-back = Back
reader-mark-unread = Mark as unread
reader-move-to = Move to
reader-snooze = Snooze
reader-remind = Remind me
# The ⋮ button that opens more actions.
reader-more = More
# In a dark theme: shows the open mail in its sender's own colors…
reader-original-colors = Show original colors
# …and back in dark colors.
reader-dark-colors = Show in dark colors
# Prints every message of the open conversation.
reader-print-all = Print all
# Opens the conversation in a window of its own.
reader-new-window = In new window
# Where the open conversation is in the list: "3 of 120".
reader-position = { $position } of { $total }
# Go to the newer conversation in the list.
reader-newer = Newer
# Go to the older conversation in the list.
reader-older = Older

## Reading pane: the conversation

# Shown in place of a conversation that was deleted or moved meanwhile.
reader-removed = This conversation was removed.
# The title of a conversation whose messages have no subject.
reader-no-subject = (no subject)
reader-collapse-all = Collapse all
reader-expand-all = Expand all
reader-unknown-sender = (unknown sender)
# A message's date with how long ago it was. $date: the full date; $ago: "2 hours ago".
reader-date-ago = { $date } ({ $ago })
# In place of the date of a reply that has not gone out yet.
reader-sending = Sending…
# Stands for the user's own address among the recipients: "to me, Bob".
reader-me = me
# Under the sender's name. $names: the recipients, separated by commas ("me, Bob").
reader-to = to { $names }
# The same when some got it as Bcc (blind carbon copy, hidden from the
# others): "to Anil, Alok, bcc: me". $bcc: those recipients.
reader-to-bcc = to { $names }, bcc: { $bcc }
# The same when everyone got it as Bcc: "bcc: me".
reader-bcc = bcc: { $names }
# Before the recipients when each has a delivered or read tick.
reader-to-label = to
# Among those, before the ones who got it as Bcc.
reader-bcc-label = bcc:
reader-tick-delivered = Delivered { $when }
reader-tick-no-bounce = Sent { $when }; no bounce came back, so it most likely arrived
reader-tick-bounced = Not delivered: bounced { $when }
reader-tick-read = Read { $when } (read receipt)
reader-tick-opened = Opened, last { $when } (open tracking)
# Tooltip of the star button on a starred message.
reader-starred = Starred
# The × on a label chip under the subject.
reader-chip-remove = Remove { $label }
# Tooltip of the star button on a message that is not starred.
reader-not-starred = Not starred
reader-too-long = The message is too long to show in full.
reader-encrypted-images = Images from the web are never loaded in encrypted mail.
reader-window-failed = Could not open a new window.

## Reading pane: message details (opened from "to me")

reader-details-from = from:
reader-details-to = to:
reader-details-cc = cc:
# Bcc: blind carbon copy, hidden from the other recipients.
reader-details-bcc = bcc:
reader-details-date = date:
reader-details-subject = subject:

## Reading pane: downloading a message

reader-downloading = Downloading this message from the server…
reader-download-failed = Could not download this message.
# A note at the bottom of the window when opening a message failed.
# $reason: what went wrong, a sentence from the mail server or the service.
reader-download-failed-reason = Could not download this message. { $reason }
reader-download-offline = This account is offline. Go online to download this message.
reader-try-again = Try again

## Reply row

reply-reply = Reply
reply-reply-all = Reply all
reply-forward = Forward

## Encrypted and signed mail

security-decrypting = Decrypting…
security-checking = Checking the signature…
security-partly-encrypted = Only part of this message is encrypted. The rest was added outside the protection and could come from anyone.
security-partly-signed = Only part of this message is signed. The rest was added outside the protection and could come from anyone.
security-encrypted = Encrypted message
security-encrypted-smime = Encrypted message (S/MIME)
security-no-key = Can't decrypt this message: it was encrypted for a key you don't have.
security-cancelled = Decrypting was cancelled.
security-damaged = Can't decrypt this message: the encrypted data is damaged or was changed.
# $tool: the program to install, such as "GnuPG (gpg)".
security-decrypt-unavailable = Can't decrypt this message: install { $tool } to read encrypted mail.
# $reason: the error GnuPG gave, in English.
security-decrypt-failed = Can't decrypt this message: { $reason }
# Takes the place of $signer below when the signer's name is not known.
security-unknown-signer = an unknown signer
# $signer: the signer's name and address, or "an unknown signer".
security-signed-verified = Signed by { $signer } · verified
security-signed-not-sender = Signed by { $signer }, who is not the sender
security-signed-untrusted = Signed by { $signer }, with a key you marked as not trusted
security-signed-unverified = Signed by { $signer } · the key is not verified
security-bad-signature = Bad signature: this message was changed after it was signed, or the signature is forged.
security-signature-expired = Signed by { $signer } · the signature has expired
security-key-expired = Signed by { $signer } · the key has expired since
security-key-revoked = Signed by { $signer } with a key that has been revoked
security-missing-key = Signed with a key you don't have, so it can't be checked
# $key: the end of the key's fingerprint, such as "658C A70C A20C 0FE0".
security-missing-key-id = Signed with a key you don't have ({ $key }), so it can't be checked
# $tool: the program to install, such as "GnuPG (gpg)".
security-signature-unavailable = Signed; install { $tool } to check the signature
security-signature-error = The signature could not be checked.
# A link under "Signed with a key you don't have": asks the sender's own
# mail domain (its Web Key Directory) for their key.
security-look-up-key = Look up key

## The key popover: the details of the key a message was signed with, and
## a key to import (looked up, or attached to the message)

key-card-verified = Verified signature
key-card-verified-detail = The signature is good and you trust this key.
key-card-unverified = Signature not verified
key-card-unverified-detail = The signature is good, but nothing confirms the key is theirs. Compare the fingerprint with them, then trust the key in GnuPG (Kleopatra or gpg --edit-key).
key-card-not-sender = Signed by someone else
key-card-not-sender-detail = The signature is good, but the key isn't the sender's.
key-card-untrusted = Key not trusted
key-card-untrusted-detail = You marked this key as not trusted in GnuPG.
key-card-signature-expired = Signature expired
key-card-signature-expired-detail = The signature was good, but it has expired.
key-card-key-expired = Key expired
key-card-key-expired-detail = The signature is good, but the key has expired since.
key-card-key-revoked = Key revoked
key-card-key-revoked-detail = Its owner revoked this key, so the signature can't be trusted.
key-card-bad = Bad signature
key-card-bad-detail = This message was changed after it was signed, or the signature is forged.
key-card-signed-by = Signed by
key-card-belongs-to = Belongs to
key-card-fingerprint = Fingerprint
# When the message was signed.
key-card-signed = Signed
# The kind of key: "OpenPGP, Ed25519". $standard and $algorithm are names.
key-card-key = Key
key-card-kind = { $standard }, { $algorithm }
key-card-created = Created
key-card-expires = Expires
key-card-never = Never
# Who issued an S/MIME certificate.
key-card-issued-by = Issued by
key-card-found-in = Found in
key-card-keyring = Your GnuPG keyring
key-card-copy = Copy fingerprint
key-card-import-title = Import this key?
# $domain: the sender's mail domain, such as "example.org".
key-card-from-directory = Found in { $domain }'s key directory.
# $name: the attachment's file name.
key-card-from-attachment = From the attachment { $name }.
key-card-import-note = Katna can then check this person's signatures and encrypt mail to them. To trust the key fully, compare the fingerprint with them.
key-card-cancel = Cancel
key-card-import = Import key
key-card-looking-up = Looking up the key…
key-card-looking-up-detail = Asking { $domain }'s key directory.
key-card-not-found = No key found
key-card-not-found-detail = { $domain } doesn't publish a key for this address. Ask the sender to send you theirs.
key-card-not-kept = The key that was found can't be used.
key-card-failed = Couldn't get the key

## Sender checks: the banner on mail that failed the checks the user's mail
## provider ran on its sender (DMARC, DKIM, SPF), and the "?" on the picture
## of a sender nothing confirmed

# $domain: the domain in the sender's address, like "bank.example".
sender-failed-title = This may not be from { $domain }
# $provider: the user's mail service ("Gmail"), or sender-provider-unknown.
sender-failed-body = It failed { $provider }'s sender checks. Be careful with links, attachments and replies.
sender-provider-unknown = your mail provider
sender-details = Details
sender-details-hide = Hide details
# Hides the banner on this message only.
sender-looks-safe = Looks safe
sender-move-to-spam = Move to spam
sender-checked-by = Checked by { $provider }
# $server: the provider's server that ran the checks, like "mx.google.com".
sender-checked-by-server = Checked by { $provider } ({ $server })
sender-dmarc = Sender domain (DMARC)
sender-dkim = Signature (DKIM)
sender-spf = Sending server (SPF)
sender-result-pass = Passed
sender-result-fail = Failed
sender-result-unsure = Not sure
sender-result-none = None
sender-result-missing = Not checked
sender-dmarc-pass = { $domain } confirms this sender.
sender-dmarc-fail = The mail doesn't match how { $domain } says its mail is sent.
sender-dmarc-none = { $domain } publishes no rules for its mail.
sender-dkim-pass = Signed by { $domain }.
sender-dkim-fail = The signature from { $domain } doesn't match the mail.
sender-dkim-none = The message wasn't signed.
sender-spf-pass = Sent from a server { $domain } lists.
sender-spf-fail = Sent from a server { $domain } doesn't list.
sender-spf-none = { $domain } doesn't list its servers.
sender-check-unsure = The check couldn't give a clear answer.
# Under the pointer on the "?" on the sender's picture.
sender-unconfirmed = { $provider } couldn't confirm this came from { $domain }. Anyone can write any sender.
# Before a link in mail that failed its sender checks opens.
sender-link-title = Open this link?
# $host: where the link goes, like "login.bank.example".
sender-link-body = This mail failed its sender checks. The link goes to { $host }:
sender-link-cancel = Cancel
sender-link-open = Open

## Open and click tracking and read receipts (the eye's popover beside a
## sent message's star, and the line above a read receipt)

# $who: a recipient's name or address. $count: how many times.
# $when: the latest time, as the list shows dates ("3:04 PM", "Tue").
tracking-opened = { $who } opened it { $count ->
    [one] once
   *[other] { $count } times
}, last { $when }
# $opens and $clicks: how many times, as $count above.
tracking-opens-clicks = { $who } opened it { $opens ->
    [one] once
   *[other] { $opens } times
} and followed a link { $clicks ->
    [one] once
   *[other] { $clicks } times
}, last { $when }
# Followed a link with pictures turned off, so no open was seen.
tracking-clicked = { $who } followed a link { $clicks ->
    [one] once
   *[other] { $clicks } times
}, last { $when }
# Apple Mail fetches pictures for privacy whether or not the mail is read.
tracking-maybe-opened = { $who } may have opened it (Apple Mail loads pictures for privacy)
# In the eye's popover when no one has opened it or followed a link.
tracking-seen-none = No one has opened it or followed a link yet
# A read receipt came back from $who.
tracking-receipt = { $who } sent a read receipt
# A read receipt came back from $who; $when as above.
tracking-receipt-read = { $who } read it (read receipt), { $when }
# On a read receipt itself.
tracking-receipt-displayed = Read receipt: { $who } opened your message
tracking-receipt-other = Read receipt: { $who } deleted or handled your message without opening it

## Remote images and pictures

remote-hidden = Images in this message are hidden.
# For a sender whose images are always shown, when the mail provider could
# not confirm that the message really comes from that address.
remote-hidden-unconfirmed = Images are hidden: the sender could not be confirmed.
# For mail that failed the sender checks of the user's mail provider.
remote-hidden-failed = Images are hidden: this mail failed its sender checks.
remote-show = Show images
remote-always-show = Always show from this sender
# The button of the file chooser that picks an account's picture.
remote-picture-use = Use
remote-picture-too-big = Pick a picture of 8 MB or less.
remote-picture-type = Pick a PNG, JPEG, GIF, WebP or SVG picture.
# $error: the system's error, in English.
remote-picture-read-failed = Cannot read the picture: { $error }
remote-picture-keep-failed = Cannot keep the picture: { $error }
remote-picture-remove-failed = Cannot remove the picture: { $error }

## Attachments

# Above a message's attachment cards.
attachment-count = { $count ->
    [one] One attachment
   *[other] { $count } attachments
}
# Tooltip of the download button on an attachment card.
attachment-save = Save
attachment-forward = Forward
attachment-save-all = Save all
attachment-save-all-tooltip = Save every attachment to a folder
# The button of the folder chooser that saves every attachment.
attachment-save-here = Save here
attachment-not-downloaded = This message is not downloaded.
attachment-open-message = Open this message to read its attachments.
attachment-not-found = This attachment could not be found in the message.
# $name: the file's name.
attachment-read-failed = Could not read { $name }
# Names an attachment that has no name, by its place in the message.
attachment-numbered = attachment { $number }
# $place: the folder, such as "Downloads".
attachment-saved-all = { $count ->
    [one] Saved { $count } file to { $place }
   *[other] Saved { $count } files to { $place }
}
# $failed: the first file that could not be saved, with the error.
attachment-saved-some = { $total ->
    [one] Saved { $saved } of { $total } file to { $place }. Could not save { $failed }
   *[other] Saved { $saved } of { $total } files to { $place }. Could not save { $failed }
}
# $path: where the file was saved.
attachment-saved-to = Saved to { $path }
# $error: the system's error, in English.
attachment-save-failed = Could not save { $name }: { $error }
attachment-open-failed = Could not open { $name }: { $error }
attachment-risky = This file could run a program, so Katna does not open it. Save it instead.
attachment-encrypted-open = This file came encrypted. Save it to open it elsewhere.

## Printing

# $error: why, in English.
print-failed = Could not print: { $error }
print-no-font = no font was found
print-opened-as-pdf = Opened as a PDF to print from there.

# The print preview, before the desktop's print dialog.
print-preview-title = Print preview
print-preview-laying-out = Laying out the pages…
print-preview-pages = { $count ->
    [one] { $count } page
   *[other] { $count } pages
}
print-preview-more = { $count ->
    [one] and { $count } more page
   *[other] and { $count } more pages
}
# Some pages chosen: "3 of 12 pages", the 3 shown before this.
print-preview-of-pages = { $total ->
    [one] of { $total } page
   *[other] of { $total } pages
}
print-preview-failed = the pages could not be shown
# Which pages print: all, or the ones typed in a box beside it.
print-preview-page-choice = Pages
print-preview-all-pages = All
# Shown in the empty box for typing pages.
print-preview-pages-hint = e.g. 1-3, 8
print-preview-pages-beyond = { $count ->
    [one] There is { $count } page
   *[other] There are { $count } pages
}
print-preview-pages-unreadable = Type pages like 1-3, 8
print-preview-paper = Paper
print-preview-a4 = A4
print-preview-letter = Letter
# How HTML mail prints: as the reading pane shows it, or its text alone.
print-preview-layout = Layout
print-preview-as-shown = As shown
print-preview-simple = Simple text
# Switch: print the background colors of HTML mail (off saves ink).
print-preview-backgrounds = Backgrounds
print-preview-cancel = Cancel
print-preview-print = Print
print-preview-print-pages = { $count ->
    [one] Print { $count } page
   *[other] Print { $count } pages
}
# In the printed page, in place of a message's text.
print-not-downloaded = (Not downloaded yet.)
print-encrypted = (Encrypted. Open it in Katna Mail to print its text.)
# In the printed page, above a message. $addresses: its recipients.
print-to = To: { $addresses }
print-cc = Cc: { $addresses }

## Message text (right-click menu in the reading pane)

# Text selected in one bubble of a chat, pinned to the top of the chat.
text-pin = Pin to top
# On the right-click menu of an address in a mail's details.
text-copy-address = Copy address
text-copy = Copy
text-select-all = Select all

## Pictures in a mail (right-click menu)

# Shows the picture in Katna's picture viewer.
image-open = Open image
# Asks where to save the picture (the desktop's save dialog).
image-save = Save image as…
image-copy = Copy image
# Only for a picture from the web: copies its web address.
image-copy-address = Copy image address
