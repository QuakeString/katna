// SPDX-License-Identifier: GPL-3.0-or-later

//! Mail waiting to be sent (`outbox`, `docs/ARCHITECTURE.md` §11).
//!
//! An outgoing message is a `message` row with no folder: it shows in no
//! mailbox and is not journaled, so clients and the search index skip it.
//! Once sent and filed (or given up), [`MailBatch::forget_outgoing`]
//! removes it; the copy in the Sent folder arrives with the next sync.
//! Accounts without an IMAP server file it locally instead
//! ([`MailBatch::file_outgoing`]).

use katna_core::AccountId;
use rusqlite::{OptionalExtension, params};

use crate::Store;
use crate::error::Result;
use crate::journal::{self, ChangeOp, ObjectKind};
use crate::mail::{FolderId, MailBatch, MessageFlags, MessageId, NewMessage};

/// Where an outgoing message is (`outbox.state`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendState {
    /// Waiting for `send_at` (the undo delay, or a retry).
    Queued,
    /// Handed to the SMTP server right now.
    Sending,
    Sent,
    /// Refused for good; the message stays for the user to fix.
    Failed,
    /// Undone before it went out.
    Cancelled,
}

impl SendState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Sending => "sending",
            Self::Sent => "sent",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "sending" => Self::Sending,
            "sent" => Self::Sent,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => Self::Queued,
        }
    }
}

/// The header by which Katna Mail asks the daemon for delivery receipts
/// on a message it queues. The daemon takes it out before the message is
/// stored, so it is never sent.
pub const DELIVERY_RECEIPT_HEADER: &str = "X-Katna-Delivery-Receipt";

/// `raw` without the [`DELIVERY_RECEIPT_HEADER`], if it had one.
pub fn take_delivery_receipt(raw: &[u8]) -> Option<Vec<u8>> {
    let name = DELIVERY_RECEIPT_HEADER.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut found = false;
    let mut skipping = false;
    let mut rest = raw;
    while !rest.is_empty() {
        let end = rest
            .iter()
            .position(|&b| b == b'\n')
            .map_or(rest.len(), |at| at + 1);
        let (line, tail) = rest.split_at(end);
        if line == b"\r\n" || line == b"\n" {
            out.extend_from_slice(rest);
            break;
        }
        if !matches!(line.first(), Some(b' ' | b'\t')) {
            skipping = line.len() > name.len()
                && line[..name.len()].eq_ignore_ascii_case(name)
                && line[name.len()] == b':';
            found |= skipping;
        }
        if !skipping {
            out.extend_from_slice(line);
        }
        rest = tail;
    }
    found.then_some(out)
}

/// One outbox row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxEntry {
    pub id: i64,
    pub account: AccountId,
    pub message: MessageId,
    pub subject: String,
    /// Unix seconds.
    pub send_at: i64,
    pub state: SendState,
    /// Refused tries so far.
    pub attempts: u32,
    /// When scheduled mail goes out (Unix seconds), if later than
    /// `send_at`. A `Sent` entry with it is held by the server until then.
    pub hold_until: Option<i64>,
    /// Sent as one tracked copy per recipient (§11, §16.1).
    pub per_recipient: bool,
    /// Delivery status notifications asked for (SMTP DSN, §16.1).
    pub delivery_receipt: bool,
}

const ENTRY_QUERY: &str = "SELECT o.id, m.account_id, o.draft_message_id, m.subject,
                                  o.send_at, o.state, o.attempts, o.hold_until, o.per_recipient,
                                  o.delivery_receipt
                           FROM outbox o JOIN message m ON m.id = o.draft_message_id";

fn entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<OutboxEntry> {
    Ok(OutboxEntry {
        id: row.get(0)?,
        account: AccountId(row.get(1)?),
        message: MessageId(row.get(2)?),
        subject: row.get(3)?,
        send_at: row.get(4)?,
        state: SendState::parse(&row.get::<_, String>(5)?),
        attempts: row.get(6)?,
        hold_until: row.get(7)?,
        per_recipient: row.get(8)?,
        delivery_receipt: row.get(9)?,
    })
}

impl Store {
    /// Every outbox entry, oldest first.
    pub fn outbox(&self) -> Result<Vec<OutboxEntry>> {
        let mut stmt = self
            .mail
            .prepare_cached(&format!("{ENTRY_QUERY} ORDER BY o.id"))?;
        let rows = stmt.query_map([], entry)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One outbox entry.
    pub fn outbox_entry(&self, id: i64) -> Result<Option<OutboxEntry>> {
        Ok(self
            .mail
            .prepare_cached(&format!("{ENTRY_QUERY} WHERE o.id = ?1"))?
            .query_row([id], entry)
            .optional()?)
    }

    /// Queued entries due at `now`, earliest first, at most `limit`.
    pub fn due_sends(&self, now: i64, limit: u32) -> Result<Vec<OutboxEntry>> {
        let mut stmt = self.mail.prepare_cached(&format!(
            "{ENTRY_QUERY} WHERE o.state = 'queued' AND o.send_at <= ?1
             ORDER BY o.send_at, o.id LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![now, limit], entry)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// When the next queued message is due, or the next held one goes
    /// out, if any.
    pub fn next_send_at(&self) -> Result<Option<i64>> {
        Ok(self
            .mail
            .prepare_cached(
                "SELECT min(at) FROM (
                     SELECT send_at AS at FROM outbox WHERE state = 'queued'
                     UNION ALL
                     SELECT hold_until FROM outbox
                     WHERE state = 'sent' AND hold_until IS NOT NULL)",
            )?
            .query_row([], |row| row.get(0))?)
    }

    /// Whether a message is being handed to a server now, or is due to be
    /// before `until`: a restart waits for it (`docs/ARCHITECTURE.md`
    /// §21.2, Running while updated).
    pub fn sending_before(&self, until: i64) -> Result<bool> {
        Ok(self
            .mail
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM outbox
                     WHERE state = 'sending' OR (state = 'queued' AND send_at < ?1))",
            )?
            .query_row([until], |row| row.get(0))?)
    }

    /// Sent entries the server held until `now` or earlier, to file.
    pub fn released_sends(&self, now: i64) -> Result<Vec<OutboxEntry>> {
        let mut stmt = self.mail.prepare_cached(&format!(
            "{ENTRY_QUERY} WHERE o.state = 'sent' AND o.hold_until <= ?1 ORDER BY o.id"
        ))?;
        let rows = stmt.query_map([now], entry)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

impl MailBatch<'_> {
    /// Stores an outgoing message of `account` outside every folder.
    pub fn add_outgoing(
        &mut self,
        account: AccountId,
        message: &NewMessage<'_>,
    ) -> Result<MessageId> {
        let hash = self.blobs().put(message.raw)?;
        let size = i64::try_from(message.raw.len()).unwrap_or(i64::MAX);
        let tx = self.tx();
        tx.prepare_cached(
            "INSERT INTO message (account_id, message_id_hdr, subject, date, size, flags,
                                  has_attachments, list_id, blob_hash, snippet)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )?
        .execute(params![
            account.0,
            message.message_id_hdr,
            message.subject.unwrap_or_default(),
            message.date,
            size,
            message.flags.bits(),
            message.has_attachments,
            message.list_id,
            hash.as_bytes(),
            message.snippet,
        ])?;
        let id = tx.last_insert_rowid();
        let mut insert_participant = tx.prepare_cached(
            "INSERT INTO participant (message_id, role, email_norm, domain, display_name)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for participant in message.participants {
            insert_participant.execute(params![
                id,
                participant.role.as_str(),
                participant.email_norm,
                participant.domain,
                participant.display_name,
            ])?;
        }
        Ok(MessageId(id))
    }

    /// Queues `message` to be sent at `send_at`. Returns the entry's ID.
    pub fn queue_send(&mut self, message: MessageId, send_at: i64) -> Result<i64> {
        self.queue_entry(message, send_at, None, false)
    }

    /// Queues `message` to be handed over at `send_at` and to go out at
    /// `hold_until` (scheduled mail). Returns the entry's ID.
    pub fn queue_held(
        &mut self,
        message: MessageId,
        send_at: i64,
        hold_until: Option<i64>,
    ) -> Result<i64> {
        self.queue_entry(message, send_at, hold_until, false)
    }

    /// Like [`Self::queue_send`]; with `per_recipient`, the message goes
    /// out as one tracked copy per recipient.
    pub fn queue_send_as(
        &mut self,
        message: MessageId,
        send_at: i64,
        per_recipient: bool,
    ) -> Result<i64> {
        self.queue_entry(message, send_at, None, per_recipient)
    }

    fn queue_entry(
        &mut self,
        message: MessageId,
        send_at: i64,
        hold_until: Option<i64>,
        per_recipient: bool,
    ) -> Result<i64> {
        let tx = self.tx();
        // Past every number given before, also those of entries undone or
        // sent and forgotten since: Katna Mail knows entries by number.
        // The highest kept in `schema_meta` (mail.db v15), which older
        // builds leave alone.
        let id: i64 = tx
            .prepare_cached(
                "INSERT INTO schema_meta (key, value)
                 SELECT 'outbox_last_id', max(
                     coalesce((SELECT CAST(value AS INTEGER) FROM schema_meta
                               WHERE key = 'outbox_last_id'), 0),
                     (SELECT coalesce(max(id), 0) FROM outbox)) + 1
                 WHERE true
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value
                 RETURNING CAST(value AS INTEGER)",
            )?
            .query_row([], |row| row.get(0))?;
        tx.prepare_cached(
            "INSERT INTO outbox (id, draft_message_id, send_at, hold_until, per_recipient)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?
        .execute(params![id, message.0, send_at, hold_until, per_recipient])?;
        Ok(id)
    }

    /// Asks for delivery status notifications when entry `id` is sent.
    pub fn ask_delivery_receipt(&mut self, id: i64) -> Result<()> {
        self.tx()
            .prepare_cached("UPDATE outbox SET delivery_receipt = 1 WHERE id = ?1")?
            .execute([id])?;
        Ok(())
    }

    /// Forgets when a sent entry goes out: it is out, and being filed.
    pub fn clear_hold(&mut self, id: i64) -> Result<()> {
        self.tx()
            .prepare_cached("UPDATE outbox SET hold_until = NULL WHERE id = ?1")?
            .execute([id])?;
        Ok(())
    }

    /// Sets an entry's state; `send_at` and `attempts` only when given.
    pub fn set_send_state(
        &mut self,
        id: i64,
        state: SendState,
        send_at: Option<i64>,
        attempts: Option<u32>,
    ) -> Result<()> {
        self.tx()
            .prepare_cached(
                "UPDATE outbox SET state = ?2, send_at = coalesce(?3, send_at),
                                   attempts = coalesce(?4, attempts)
                 WHERE id = ?1",
            )?
            .execute(params![id, state.as_str(), send_at, attempts])?;
        Ok(())
    }

    /// Cancels a queued entry. Returns `false` once it is being sent or
    /// done: SMTP cannot take mail back.
    pub fn cancel_send(&mut self, id: i64) -> Result<bool> {
        Ok(self
            .tx()
            .prepare_cached(
                "UPDATE outbox SET state = 'cancelled' WHERE id = ?1 AND state = 'queued'",
            )?
            .execute([id])?
            > 0)
    }

    /// Takes queued entry `id` to send it now. Returns `false` when it is
    /// not queued any more: undone since it was found due, say.
    pub fn claim_send(&mut self, id: i64) -> Result<bool> {
        Ok(self
            .tx()
            .prepare_cached(
                "UPDATE outbox SET state = 'sending' WHERE id = ?1 AND state = 'queued'",
            )?
            .execute([id])?
            > 0)
    }

    /// Puts entries left `sending` by a crash back in the queue. The
    /// server may have taken them already; sending twice beats losing mail.
    pub fn requeue_sending(&mut self) -> Result<usize> {
        Ok(self
            .tx()
            .prepare_cached("UPDATE outbox SET state = 'queued' WHERE state = 'sending'")?
            .execute([])?)
    }

    /// Removes the outbox entries of `message`, and the message itself if
    /// no folder holds it.
    pub fn forget_outgoing(&mut self, message: MessageId) -> Result<()> {
        let tx = self.tx();
        tx.prepare_cached("DELETE FROM outbox WHERE draft_message_id = ?1")?
            .execute([message.0])?;
        let unfiled: bool = tx
            .prepare_cached(
                "SELECT NOT EXISTS (SELECT 1 FROM message_location WHERE message_id = ?1)",
            )?
            .query_row([message.0], |row| row.get(0))?;
        if unfiled {
            tx.prepare_cached("DELETE FROM participant WHERE message_id = ?1")?
                .execute([message.0])?;
            tx.prepare_cached("DELETE FROM message WHERE id = ?1")?
                .execute([message.0])?;
        }
        Ok(())
    }

    /// Files a sent message in a local `folder` (accounts without an IMAP
    /// server) and takes it out of the outbox.
    pub fn file_outgoing(&mut self, message: MessageId, folder: FolderId) -> Result<()> {
        let tx = self.tx();
        let added = tx
            .prepare_cached(
                "INSERT OR IGNORE INTO message_location (message_id, folder_id) VALUES (?1, ?2)",
            )?
            .execute(params![message.0, folder.0])?;
        tx.prepare_cached("UPDATE message SET flags = flags | ?2 WHERE id = ?1")?
            .execute(params![message.0, MessageFlags::SEEN.bits()])?;
        if added > 0 {
            journal::record(tx, ObjectKind::Message, message.0, ChangeOp::Insert)?;
        }
        self.forget_outgoing(message)
    }

    /// Forgets every outgoing message of `account`, for example when it
    /// is removed.
    pub fn clear_outbox(&mut self, account: AccountId) -> Result<()> {
        let ids: Vec<i64> = {
            let tx = self.tx();
            let mut stmt = tx.prepare_cached(
                "SELECT o.draft_message_id FROM outbox o
                 JOIN message m ON m.id = o.draft_message_id WHERE m.account_id = ?1",
            )?;
            let rows = stmt.query_map([account.0], |row| row.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        for id in ids {
            self.forget_outgoing(MessageId(id))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MessageFlags, Mode};
    use katna_core::{AccountKind, Paths};

    fn outgoing<'a>(raw: &'a [u8], subject: &'a str) -> NewMessage<'a> {
        NewMessage {
            raw,
            message_id_hdr: None,
            subject: Some(subject),
            date: None,
            flags: MessageFlags::SEEN,
            has_attachments: false,
            list_id: None,
            snippet: None,
            participants: &[],
            in_reply_to: None,
            references: &[],
            category: None,
        }
    }

    #[test]
    fn queue_cancel_and_forget() {
        let tmp = tempfile::tempdir().unwrap();
        let mut store = Store::open(&Paths::with_root(tmp.path()), Mode::ReadWrite).unwrap();
        let account = store
            .add_account(AccountKind::Imap, "Work", "ada@example.org")
            .unwrap()
            .id;
        let mut batch = store.mail_batch().unwrap();
        let first = batch
            .add_outgoing(account, &outgoing(b"Subject: one\r\n\r\nHi.\r\n", "one"))
            .unwrap();
        let second = batch
            .add_outgoing(account, &outgoing(b"Subject: two\r\n\r\nHi.\r\n", "two"))
            .unwrap();
        let a = batch.queue_send(first, 100).unwrap();
        let b = batch.queue_send(second, 50).unwrap();
        batch.commit().unwrap();

        assert_eq!(store.next_send_at().unwrap(), Some(50));
        assert!(!store.sending_before(50).unwrap(), "due at 50, not before");
        assert!(store.sending_before(51).unwrap());
        assert!(store.due_sends(10, 10).unwrap().is_empty());
        let due = store.due_sends(100, 10).unwrap();
        assert_eq!(due.iter().map(|e| e.id).collect::<Vec<_>>(), [b, a]);
        assert_eq!(due[1].subject, "one");
        assert_eq!(due[1].state, SendState::Queued);
        // Outgoing mail is in no folder.
        assert!(
            store.messages_by_id(&[first]).unwrap()[0]
                .locations
                .is_empty()
        );

        let mut batch = store.mail_batch().unwrap();
        batch
            .set_send_state(b, SendState::Sending, None, None)
            .unwrap();
        assert!(!batch.cancel_send(b).unwrap(), "too late");
        assert!(batch.cancel_send(a).unwrap());
        assert_eq!(batch.requeue_sending().unwrap(), 1);
        batch
            .set_send_state(b, SendState::Queued, Some(300), Some(1))
            .unwrap();
        batch.commit().unwrap();
        assert_eq!(
            store.outbox_entry(a).unwrap().unwrap().state,
            SendState::Cancelled
        );
        let retried = store.outbox_entry(b).unwrap().unwrap();
        assert_eq!((retried.send_at, retried.attempts), (300, 1));
        assert_eq!(store.next_send_at().unwrap(), Some(300));

        let mut batch = store.mail_batch().unwrap();
        batch.forget_outgoing(second).unwrap();
        batch.clear_outbox(account).unwrap();
        batch.commit().unwrap();
        assert!(store.outbox().unwrap().is_empty());
        assert!(store.messages_by_id(&[first, second]).unwrap().is_empty());
    }

    /// Undo send forgets the entry; the message sent again after editing
    /// must not take its number, which Katna Mail knows as gone out.
    #[test]
    fn a_forgotten_entry_s_number_is_never_given_again() {
        let tmp = tempfile::tempdir().unwrap();
        let mut store = Store::open(&Paths::with_root(tmp.path()), Mode::ReadWrite).unwrap();
        let account = store
            .add_account(AccountKind::Imap, "Work", "ada@example.org")
            .unwrap()
            .id;
        let queue = |store: &mut Store| {
            let mut batch = store.mail_batch().unwrap();
            let message = batch
                .add_outgoing(account, &outgoing(b"Subject: hi\r\n\r\nHi.\r\n", "hi"))
                .unwrap();
            let id = batch.queue_send(message, 100).unwrap();
            batch.commit().unwrap();
            (message, id)
        };
        let (message, undone) = queue(&mut store);
        let mut batch = store.mail_batch().unwrap();
        assert!(batch.cancel_send(undone).unwrap());
        batch.forget_outgoing(message).unwrap();
        batch.commit().unwrap();
        assert!(store.outbox().unwrap().is_empty());

        let (message, again) = queue(&mut store);
        assert!(again > undone, "{again} after {undone}");
        // Sent and filed: forgotten too.
        let mut batch = store.mail_batch().unwrap();
        batch.forget_outgoing(message).unwrap();
        batch.commit().unwrap();
        let (_, third) = queue(&mut store);
        assert!(third > again, "{third} after {again}");
    }

    /// The outbox found an entry due, and Undo came before it was taken.
    #[test]
    fn an_undone_entry_cannot_be_taken_to_send() {
        let tmp = tempfile::tempdir().unwrap();
        let mut store = Store::open(&Paths::with_root(tmp.path()), Mode::ReadWrite).unwrap();
        let account = store
            .add_account(AccountKind::Imap, "Work", "ada@example.org")
            .unwrap()
            .id;
        let mut batch = store.mail_batch().unwrap();
        let message = batch
            .add_outgoing(account, &outgoing(b"Subject: hi\r\n\r\nHi.\r\n", "hi"))
            .unwrap();
        let id = batch.queue_send(message, 100).unwrap();
        batch.commit().unwrap();
        assert_eq!(store.due_sends(100, 10).unwrap().len(), 1);

        let mut batch = store.mail_batch().unwrap();
        assert!(batch.cancel_send(id).unwrap());
        assert!(!batch.claim_send(id).unwrap(), "undone: not sent");
        batch.commit().unwrap();
        assert_eq!(
            store.outbox_entry(id).unwrap().unwrap().state,
            SendState::Cancelled
        );
    }

    #[test]
    fn the_receipt_header_is_taken_out() {
        let raw = b"X-Katna-Delivery-Receipt: yes\r\nFrom: a@x.org\r\n\r\nX-Katna-Delivery-Receipt: body\r\n";
        assert_eq!(
            take_delivery_receipt(raw).unwrap(),
            b"From: a@x.org\r\n\r\nX-Katna-Delivery-Receipt: body\r\n".to_vec()
        );
        assert_eq!(take_delivery_receipt(b"From: a@x.org\r\n\r\nHi\r\n"), None);
    }
}
