# Future Plan: Stalwart Calendar & Contacts Integration

**Date:** 2026-12-10  
**Mail / Groupware Host:** `https://mail.faizal.uk` (Stalwart `v0.16.21` on `my-mac`)

---

## Overview

Stalwart already runs on `mail.faizal.uk` with active **JMAP** (`https://mail.faizal.uk/jmap/`), **CalDAV**, and **CardDAV** capabilities (`urn:ietf:params:jmap:calendars`, `urn:ietf:params:jmap:contacts`). Instead of building separate calendar and contact databases from scratch, future Nexus apps can use Stalwart as the single source of truth so events and contacts stay synced across web, mobile, and desktop clients.

---

## 1. Skylight Calendar Integration (Stalwart Calendar)

- **Target:** Future **Skylight Calendar** project (wall/dashboard/personal calendar view).
- **Protocols available on `mail.faizal.uk`:**
  - **JMAP Calendars** (`urn:ietf:params:jmap:calendars`, `urn:ietf:params:jmap:calendars:parse`) — preferred for web/Rust/Node apps (JSON over HTTPS at `https://mail.faizal.uk/jmap/`).
  - **CalDAV** (`https://mail.faizal.uk`) — for standard calendar clients (Apple Calendar, DAVx5 on Android, Thunderbird).
- **Planned Architecture:**
  1. **Dedicated App Password:** Create a scoped **App Password** in Stalwart (`me@faizal.uk` or a dedicated family/wall-display account) with optional **Allowed IPs** / expiration.
  2. **Backend Proxy / Sync:** Fetch `Calendar` and `CalendarEvent` objects via JMAP (`Calendar/get`, `CalendarEvent/query`, `CalendarEvent/get`) in `core-hub` or Skylight's backend so credentials stay server-side.
  3. **Real-Time Updates:** Use JMAP `EventSource` / `WebSocket` (`urn:ietf:params:jmap:websocket` / `urn:ietf:params:jmap:emailpush`) or periodic delta sync (`CalendarEvent/changes`) to keep the Skylight display updated without polling full calendars.
  4. **Scheduling & Reminders:** Leverage `calendarSchedulingReceive`, `calendarSchedulingSend`, and `calendarAlarmsSend` for invites and notifications.

---

## 2. Personal Manager Integration (Stalwart Contacts)

- **Target:** **Personal Manager** (CRM / personal contacts & relationship manager).
- **Protocols available on `mail.faizal.uk`:**
  - **JMAP Contacts** (`urn:ietf:params:jmap:contacts`, `urn:ietf:params:jmap:contacts:parse`) — JSON over HTTPS at `https://mail.faizal.uk/jmap/`.
  - **CardDAV** (`https://mail.faizal.uk`) — for syncing the same address book to iOS/macOS Contacts and Android (via DAVx5).
- **Planned Architecture:**
  1. **Single Address Book:** Store contacts in Stalwart (`AddressBook/get`, `ContactCard/get`, `ContactCard/set`) so edits in Personal Manager automatically appear on phones and email autocomplete.
  2. **Delta Sync:** Use `ContactCard/changes` and `state` tokens for fast incremental sync.
  3. **Auth & Security:** Use a dedicated Stalwart **App Password** (or OIDC `urn:ietf:params:oauth:scope:contacts` token) stored in server-side `.env` / secrets, never in client-side code.

---

## 3. Pre-Integration Checklist

- [ ] Confirm `CalDAV` / `CardDAV` well-known discovery (`/.well-known/caldav`, `/.well-known/carddav`) works cleanly through `mail.faizal.uk` Nginx.
- [ ] Add `_caldavs._tcp.faizal.uk` and `_carddavs._tcp.faizal.uk` SRV records in Cloudflare DNS (`0 1 443 mail.faizal.uk`) for automatic client discovery.
- [ ] Create dedicated App Passwords in Stalwart for **Skylight Calendar** and **Personal Manager** with least-privilege permissions and IP restrictions where applicable.
