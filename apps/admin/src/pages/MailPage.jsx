import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  Bold,
  CheckCircle2,
  Code,
  Copy,
  Eye,
  Heading2,
  Italic,
  Link2,
  List,
  ListOrdered,
  Mail,
  Paperclip,
  Pencil,
  Plus,
  Quote,
  Redo2,
  RefreshCw,
  RemoveFormatting,
  Search,
  Send,
  Shield,
  Strikethrough,
  Trash2,
  Underline,
  Undo2,
  Users,
  X,
} from 'lucide-react';
import { nexusAuth } from '@nexus/auth';
import { ConfirmButton, EmptyState, SubNavPills, formatDate } from '../components/ui';

const SUB_TABS = [
  { id: 'compose', label: 'Compose' },
  { id: 'composer', label: 'Acknowledgment' },
  { id: 'contacts', label: 'Contacts' },
  { id: 'filters', label: 'Rules & Filters' },
  { id: 'logs', label: 'Logs & Cooldowns' },
];

const CONTACT_FILTERS = [
  { id: 'all', label: 'All' },
  { id: 'people', label: 'People' },
  { id: 'system', label: 'System / Ignored' },
  { id: 'never', label: 'Never Reply' },
  { id: 'always', label: 'Always Reply' },
];

const EMPTY_CONFIG = {
  enabled: 'true',
  cooldown_days: '7',
  suppress_self: 'true',
  suppress_bulk: 'true',
  whitelist: '',
  blacklist: '',
  from_name: '',
  from_email: '',
  reply_to: '',
  hero_banner_url: '',
  headline: '',
  salutation: '',
  body_paragraph: '',
  response_window: '',
  callout_message: '',
  closing_paragraph: '',
  cta_primary_text: '',
  cta_primary_url: '',
  cta_secondary_text: '',
  cta_secondary_url: '',
  footer_note: '',
};

const EMPTY_CONTACT_FORM = {
  email: '',
  name: '',
  notes: '',
  tags: '',
  auto_reply_mode: 'auto',
};

function modeBadgeClasses(mode) {
  if (mode === 'always') return 'bg-[#89ff00]/15 border-[#89ff00]/40 text-[#89ff00]';
  if (mode === 'never') return 'bg-rose-500/15 border-rose-500/35 text-rose-300';
  return 'bg-white/[0.05] border-white/15 text-slate-300';
}

function modeLabel(mode) {
  if (mode === 'always') return 'Always';
  if (mode === 'never') return 'Never';
  return 'Auto';
}

export function MailPage({ onNotify }) {
  const [sub, setSub] = useState('composer');
  const [config, setConfig] = useState(EMPTY_CONFIG);
  const [loading, setLoading] = useState(true);
  const [saveState, setSaveState] = useState('saved'); // 'saved' | 'saving' | 'error'
  const [testing, setTesting] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [testTo, setTestTo] = useState('');
  const [previewHtml, setPreviewHtml] = useState('');
  const [previewLoading, setPreviewLoading] = useState(false);
  const [logs, setLogs] = useState([]);

  // Contact Book state
  const [contacts, setContacts] = useState([]);
  const [contactsLoading, setContactsLoading] = useState(false);
  const [contactQuery, setContactQuery] = useState('');
  const [contactFilter, setContactFilter] = useState('all');
  const [editingContact, setEditingContact] = useState(null); // null | contact object (or { isNew: true })
  const [contactForm, setContactForm] = useState(EMPTY_CONTACT_FORM);
  const [savingContact, setSavingContact] = useState(false);

  // Manual Branded Composer state
  const [compose, setCompose] = useState({
    to: '',
    cc: '',
    bcc: '',
    reply_to: '',
    subject: '',
    from_name: 'Mohammad Faizal',
    body: 'Hi there,\n\n',
    show_badge: false,
    badge_text: 'REPLY',
    show_hero: false,
    hero_banner_url: '',
  });
  const [showCc, setShowCc] = useState(false);
  const [showBcc, setShowBcc] = useState(false);
  const [showReplyTo, setShowReplyTo] = useState(false);
  const [composePreviewHtml, setComposePreviewHtml] = useState('');
  const [composePreviewLoading, setComposePreviewLoading] = useState(false);
  const [sendingCompose, setSendingCompose] = useState(false);
  const [attachments, setAttachments] = useState([]); // Regular file attachments only (via Attach button)
  const inlineImagesRef = useRef(new Map()); // cid -> { cid, filename, content_type, size, content_base64 }
  const composeEditorRef = useRef(null);
  const fileInputRef = useRef(null);

  const hydratedRef = useRef(false);
  const saveTimerRef = useRef(null);

  const loadPreview = useCallback(async (emailOverride) => {
    setPreviewLoading(true);
    try {
      const targetEmail = (emailOverride ?? testTo).trim() || 'preview@example.com';
      const html = await nexusAuth.request(
        `/api/admin/auto-responder/preview-html?email=${encodeURIComponent(targetEmail)}`,
        { responseType: 'text' }
      );
      if (typeof html === 'string') setPreviewHtml(html);
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to load preview.');
    } finally {
      setPreviewLoading(false);
    }
  }, [onNotify, testTo]);

  const loadConfig = useCallback(async () => {
    setLoading(true);
    try {
      const res = await nexusAuth.request('/api/admin/auto-responder/config');
      if (res?.config) {
        setConfig((prev) => ({ ...prev, ...res.config }));
      }
      hydratedRef.current = true;
      setSaveState('saved');
    } catch (err) {
      setSaveState('error');
      onNotify?.('error', err.message || 'Failed to load auto-responder config.');
    } finally {
      setLoading(false);
    }
  }, [onNotify]);

  const loadLogs = useCallback(async () => {
    try {
      const res = await nexusAuth.request('/api/admin/auto-responder/logs');
      setLogs(Array.isArray(res?.logs) ? res.logs : []);
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to load auto-responder logs.');
    }
  }, [onNotify]);

  const loadContacts = useCallback(async (q = contactQuery, filter = contactFilter) => {
    setContactsLoading(true);
    try {
      const qs = new URLSearchParams();
      if (q.trim()) qs.set('q', q.trim());
      if (filter && filter !== 'all') qs.set('filter', filter);
      const res = await nexusAuth.request(`/api/admin/auto-responder/contacts?${qs.toString()}`);
      setContacts(Array.isArray(res?.contacts) ? res.contacts : []);
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to load contacts.');
    } finally {
      setContactsLoading(false);
    }
  }, [contactFilter, contactQuery, onNotify]);

  useEffect(() => {
    loadConfig();
    loadLogs();
    loadPreview('preview@example.com');
    loadContacts('', 'all');
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (sub === 'contacts') {
      const t = setTimeout(() => loadContacts(contactQuery, contactFilter), 200);
      return () => clearTimeout(t);
    }
    return undefined;
  }, [sub, contactQuery, contactFilter, loadContacts]);

  const getActiveInlineCids = useCallback((markdown) => {
    const cids = new Set();
    const re = /!\[[^\]]*\]\(cid:([a-zA-Z0-9_-]+)\)/g;
    let m;
    while ((m = re.exec(markdown || '')) !== null) {
      cids.add(m[1]);
    }
    return Array.from(cids);
  }, []);

  const loadComposePreview = useCallback(async (draft) => {
    setComposePreviewLoading(true);
    try {
      // Send only text fields to /preview; substitute cid:<id> locally for instant zero-upload preview.
      const res = await nexusAuth.request('/api/admin/mail/preview', {
        method: 'POST',
        body: JSON.stringify(draft),
      });
      if (res?.html) {
        let rendered = res.html;
        for (const cid of getActiveInlineCids(draft.body)) {
          const img = inlineImagesRef.current.get(cid);
          if (img?.content_base64) {
            rendered = rendered.replaceAll(`cid:${cid}`, img.content_base64);
          }
        }
        setComposePreviewHtml(rendered);
      }
    } catch {
      // silent during typing
    } finally {
      setComposePreviewLoading(false);
    }
  }, [getActiveInlineCids]);

  useEffect(() => {
    if (sub !== 'compose') return undefined;
    const t = setTimeout(() => loadComposePreview(compose), 350);
    return () => clearTimeout(t);
  }, [sub, compose, loadComposePreview]);

  // Seed editor DOM once when switching into Compose tab
  useEffect(() => {
    if (sub === 'compose' && composeEditorRef.current && composeEditorRef.current.innerHTML === '') {
      composeEditorRef.current.innerHTML = '<p>Hi there,</p><p><br></p>';
    }
  }, [sub]);

  const serializeEditorNode = (node) => {
    if (node.nodeType === Node.TEXT_NODE) {
      return node.nodeValue || '';
    }
    if (node.nodeType !== Node.ELEMENT_NODE) return '';
    const tag = node.tagName.toLowerCase();
    if (tag === 'img') {
      const cid = node.getAttribute('data-cid');
      const alt = (node.getAttribute('alt') || 'image').replace(/[\[\]]/g, '');
      if (cid) return `\n![${alt}](cid:${cid})\n`;
      const src = node.getAttribute('src') || '';
      if (src.startsWith('https://') || src.startsWith('http://')) {
        return `\n![${alt}](${src})\n`;
      }
      return '';
    }
    if (tag === 'br') return '\n';
    const inner = Array.from(node.childNodes).map(serializeEditorNode).join('');
    if (tag === 'strong' || tag === 'b') return inner ? `**${inner}**` : '';
    if (tag === 'em' || tag === 'i') return inner ? `*${inner}*` : '';
    if (tag === 'u') return inner ? `__${inner}__` : '';
    if (tag === 's' || tag === 'strike' || tag === 'del') return inner ? `~~${inner}~~` : '';
    if (tag === 'code') return inner ? `\`${inner}\`` : '';
    if (tag === 'a') {
      const href = node.getAttribute('href') || '';
      return href && inner ? `[${inner}](${href})` : inner;
    }
    if (tag === 'h1') return `# ${inner.trim()}\n\n`;
    if (tag === 'h2' || tag === 'h3') return `## ${inner.trim()}\n\n`;
    if (tag === 'blockquote') {
      return inner.trim().split('\n').map((l) => `> ${l}`).join('\n') + '\n\n';
    }
    if (tag === 'li') return `- ${inner.trim()}\n`;
    if (tag === 'ul' || tag === 'ol') return `${inner}\n`;
    if (tag === 'p' || tag === 'div') return `${inner}\n\n`;
    return inner;
  };

  const syncEditorBody = useCallback(() => {
    const el = composeEditorRef.current;
    if (!el) return;
    const raw = Array.from(el.childNodes).map(serializeEditorNode).join('');
    const cleaned = raw.replace(/\n{3,}/g, '\n\n').trim();
    setCompose((p) => ({ ...p, body: cleaned }));
  }, []);

  const formatBytes = (bytes) => {
    if (!bytes) return '0 B';
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  };

  const applyFormat = (kind) => {
    const el = composeEditorRef.current;
    if (!el) return;
    el.focus();
    if (kind === 'undo') {
      document.execCommand('undo', false, null);
    } else if (kind === 'redo') {
      document.execCommand('redo', false, null);
    } else if (kind === 'bold') {
      document.execCommand('bold', false, null);
    } else if (kind === 'italic') {
      document.execCommand('italic', false, null);
    } else if (kind === 'underline') {
      document.execCommand('underline', false, null);
    } else if (kind === 'strike') {
      document.execCommand('strikeThrough', false, null);
    } else if (kind === 'heading') {
      document.execCommand('formatBlock', false, '<h2>');
    } else if (kind === 'quote') {
      document.execCommand('formatBlock', false, '<blockquote>');
    } else if (kind === 'list') {
      document.execCommand('insertUnorderedList', false, null);
    } else if (kind === 'ordered') {
      document.execCommand('insertOrderedList', false, null);
    } else if (kind === 'clear') {
      document.execCommand('removeFormat', false, null);
    } else if (kind === 'code') {
      const sel = window.getSelection()?.toString() || 'code';
      document.execCommand('insertHTML', false, `<code>${sel.replace(/</g, '&lt;').replace(/>/g, '&gt;')}</code>`);
    } else if (kind === 'link') {
      const url = window.prompt('Enter URL (https://...)', 'https://');
      if (!url) return;
      const safe = url.trim();
      if (!safe.startsWith('https://') && !safe.startsWith('http://') && !safe.startsWith('mailto:')) {
        onNotify?.('error', 'URL must start with https://, http://, or mailto:');
        return;
      }
      document.execCommand('createLink', false, safe);
    }
    syncEditorBody();
  };

  const handleFilesSelected = async (e) => {
    const files = Array.from(e.target.files || []);
    e.target.value = '';
    if (!files.length) return;

    const inlineBytes = getActiveInlineCids(compose.body).reduce(
      (sum, cid) => sum + (inlineImagesRef.current.get(cid)?.size || 0),
      0
    );
    const existingBytes = attachments.reduce((sum, a) => sum + (a.size || 0), 0);
    let runningBytes = existingBytes + inlineBytes;
    const added = [];

    for (const file of files) {
      if (attachments.length + added.length >= 10) {
        onNotify?.('error', 'Maximum 10 file attachments per email.');
        break;
      }
      if (runningBytes + file.size > 10 * 1024 * 1024) {
        onNotify?.('error', `Skipping ${file.name}: exceeds 10 MB total limit.`);
        continue;
      }
      const dataUrl = await new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result || ''));
        reader.onerror = () => reject(new Error(`Failed to read ${file.name}`));
        reader.readAsDataURL(file);
      });
      runningBytes += file.size;
      added.push({
        id: `${file.name}-${file.size}-${Date.now()}-${Math.random()}`,
        filename: file.name,
        content_type: file.type || 'application/octet-stream',
        size: file.size,
        content_base64: dataUrl,
      });
    }

    if (added.length) setAttachments((prev) => [...prev, ...added]);
  };

  const handleComposePaste = async (e) => {
    const items = Array.from(e.clipboardData?.items || []);
    const imageFiles = items
      .filter((item) => item.kind === 'file' && item.type.startsWith('image/'))
      .map((item) => item.getAsFile())
      .filter(Boolean);
    if (!imageFiles.length) return;

    e.preventDefault();
    const activeCids = getActiveInlineCids(compose.body);
    let runningBytes =
      attachments.reduce((sum, a) => sum + (a.size || 0), 0) +
      activeCids.reduce((sum, cid) => sum + (inlineImagesRef.current.get(cid)?.size || 0), 0);

    let insertedCount = 0;
    for (const file of imageFiles) {
      if (runningBytes + file.size > 10 * 1024 * 1024) {
        onNotify?.('error', 'Pasted image exceeds the 10 MB total email limit.');
        continue;
      }
      const ext = (file.type.split('/')[1] || 'png').replace('jpeg', 'jpg').replace(/[^a-z0-9]/gi, '');
      const cid = `img_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`;
      const filename = file.name && file.name !== 'image.png' ? file.name : `pasted-${cid}.${ext}`;
      const dataUrl = await new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result || ''));
        reader.onerror = () => reject(new Error('Failed to read pasted image'));
        reader.readAsDataURL(file);
      });
      runningBytes += file.size;
      inlineImagesRef.current.set(cid, {
        cid,
        filename,
        content_type: file.type || 'image/png',
        size: file.size,
        content_base64: dataUrl,
      });

      const el = composeEditorRef.current;
      if (el) {
        el.focus();
        const imgHtml = `<p><img src="${dataUrl}" data-cid="${cid}" alt="${filename}" style="max-width:100%;height:auto;border-radius:8px;margin:8px 0;display:block;" /></p><p><br></p>`;
        document.execCommand('insertHTML', false, imgHtml);
      }
      insertedCount += 1;
    }

    if (insertedCount > 0) {
      syncEditorBody();
    }
  };

  const handleSendCompose = async (e) => {
    e.preventDefault();
    syncEditorBody();
    const currentBody = composeEditorRef.current
      ? Array.from(composeEditorRef.current.childNodes).map(serializeEditorNode).join('').replace(/\n{3,}/g, '\n\n').trim()
      : compose.body;
    if (!compose.to.trim() || !compose.subject.trim() || !currentBody) return;

    // Only include inline images that are STILL present in the editor DOM (deleting/cutting removes them!)
    const activeInline = getActiveInlineCids(currentBody)
      .map((cid) => inlineImagesRef.current.get(cid))
      .filter(Boolean)
      .map(({ filename, content_type, content_base64, cid }) => ({
        filename,
        content_type,
        content_base64,
        content_id: cid,
      }));

    const regularAtts = attachments.map(({ filename, content_type, content_base64 }) => ({
      filename,
      content_type,
      content_base64,
    }));

    setSendingCompose(true);
    try {
      const res = await nexusAuth.request('/api/admin/mail/send', {
        method: 'POST',
        body: JSON.stringify({
          ...compose,
          body: currentBody,
          attachments: [...activeInline, ...regularAtts],
        }),
      });
      if (res?.success) {
        onNotify?.('success', res.message || `Email sent to ${compose.to.trim()}.`);
        setCompose((p) => ({ ...p, to: '', subject: '', body: 'Hi there,\n\n' }));
        if (composeEditorRef.current) composeEditorRef.current.innerHTML = '<p>Hi there,</p><p><br></p>';
        inlineImagesRef.current.clear();
        setAttachments([]);
        loadLogs();
        loadContacts(contactQuery, contactFilter);
      } else {
        onNotify?.('error', res?.error || 'Failed to send email.');
      }
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to send email.');
    } finally {
      setSendingCompose(false);
    }
  };

  const handleCopyComposeHtml = async () => {
    try {
      if (!composePreviewHtml) return;
      await navigator.clipboard.writeText(composePreviewHtml);
      onNotify?.('success', 'Branded email HTML copied to clipboard.');
    } catch {
      onNotify?.('error', 'Clipboard copy failed.');
    }
  };

  const handleCopyGmailSignature = async () => {
    try {
      const res = await nexusAuth.request('/api/admin/mail/signature');
      if (res?.html) {
        await navigator.clipboard.writeText(res.html);
        onNotify?.('success', 'Gmail signature HTML copied to clipboard.');
      }
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to copy signature.');
    }
  };

  const persistConfig = useCallback(async (nextConfig, { refreshPreview = true } = {}) => {
    setSaveState('saving');
    try {
      const settings = {};
      Object.entries(nextConfig).forEach(([k, v]) => {
        settings[`auto_responder_${k}`] = String(v ?? '');
      });
      await nexusAuth.request('/api/admin/auto-responder/config', {
        method: 'POST',
        body: JSON.stringify({ settings }),
      });
      setSaveState('saved');
      if (refreshPreview) loadPreview();
    } catch (err) {
      setSaveState('error');
      onNotify?.('error', err.message || 'Auto-save failed.');
    }
  }, [loadPreview, onNotify]);

  // Debounced auto-save for text/filter fields
  const updateField = (key, value) => {
    setConfig((prev) => {
      const next = { ...prev, [key]: value };
      if (hydratedRef.current) {
        if (saveTimerRef.current) clearTimeout(saveTimerRef.current);
        setSaveState('saving');
        saveTimerRef.current = setTimeout(() => {
          persistConfig(next);
        }, 600);
      }
      return next;
    });
  };

  // Immediate save for master ON/OFF toggle
  const toggleEnabled = () => {
    const nextEnabled = String(config.enabled).toLowerCase() === 'true' ? 'false' : 'true';
    const next = { ...config, enabled: nextEnabled };
    setConfig(next);
    if (saveTimerRef.current) clearTimeout(saveTimerRef.current);
    persistConfig(next, { refreshPreview: false });
  };

  useEffect(() => () => {
    if (saveTimerRef.current) clearTimeout(saveTimerRef.current);
  }, []);

  const handleSendTest = async (e) => {
    e.preventDefault();
    const to = testTo.trim();
    if (!to) return;
    setTesting(true);
    try {
      const res = await nexusAuth.request('/api/admin/auto-responder/test', {
        method: 'POST',
        body: JSON.stringify({ to }),
      });
      if (res?.success) {
        onNotify?.('success', res.message || `Test auto-reply sent to ${to}.`);
        loadLogs();
      } else {
        onNotify?.('error', res?.error || 'Test auto-reply failed.');
      }
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to send test auto-reply.');
    } finally {
      setTesting(false);
    }
  };

  const handleClearCooldown = async (email = null) => {
    setClearing(true);
    try {
      const res = await nexusAuth.request('/api/admin/auto-responder/clear-cooldown', {
        method: 'POST',
        body: JSON.stringify(email ? { email } : {}),
      });
      onNotify?.('success', `Cleared ${res?.cleared ?? 0} cooldown record(s).`);
      loadLogs();
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to clear cooldown.');
    } finally {
      setClearing(false);
    }
  };

  // ── Contact Book Actions ────────────────────────────────────────────────────

  const openAddContact = () => {
    setContactForm(EMPTY_CONTACT_FORM);
    setEditingContact({ isNew: true });
  };

  const openEditContact = (c) => {
    setContactForm({
      email: c.email || '',
      name: c.name || '',
      notes: c.notes || '',
      tags: c.tags || '',
      auto_reply_mode: c.auto_reply_mode || 'auto',
    });
    setEditingContact(c);
  };

  const handleSaveContact = async (e) => {
    e.preventDefault();
    setSavingContact(true);
    try {
      if (editingContact?.isNew) {
        await nexusAuth.request('/api/admin/auto-responder/contacts', {
          method: 'POST',
          body: JSON.stringify(contactForm),
        });
        onNotify?.('success', `Added ${contactForm.email.trim()}.`);
      } else {
        await nexusAuth.request(
          `/api/admin/auto-responder/contacts/${encodeURIComponent(editingContact.email)}`,
          {
            method: 'PUT',
            body: JSON.stringify({
              name: contactForm.name,
              notes: contactForm.notes,
              tags: contactForm.tags,
              auto_reply_mode: contactForm.auto_reply_mode,
            }),
          }
        );
        onNotify?.('success', `Updated ${editingContact.email}.`);
      }
      setEditingContact(null);
      loadContacts(contactQuery, contactFilter);
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to save contact.');
    } finally {
      setSavingContact(false);
    }
  };

  const handleToggleContactReply = async (c) => {
    try {
      const res = await nexusAuth.request(
        `/api/admin/auto-responder/contacts/${encodeURIComponent(c.email)}/toggle-reply`,
        { method: 'POST', body: JSON.stringify({}) }
      );
      setContacts((prev) =>
        prev.map((item) =>
          item.email === c.email ? { ...item, auto_reply_mode: res.auto_reply_mode } : item
        )
      );
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to update contact auto-reply mode.');
    }
  };

  const handleDeleteContact = async (email) => {
    try {
      await nexusAuth.request(
        `/api/admin/auto-responder/contacts/${encodeURIComponent(email)}`,
        { method: 'DELETE' }
      );
      onNotify?.('success', `Deleted ${email}.`);
      if (editingContact?.email === email) setEditingContact(null);
      loadContacts(contactQuery, contactFilter);
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to delete contact.');
    }
  };

  const isEnabled = String(config.enabled).toLowerCase() === 'true';

  const inputClass =
    'w-full px-3.5 py-2 rounded-xl bg-white/[0.04] border border-white/10 text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50';
  const labelClass = 'block text-[11px] font-medium text-slate-400 mb-1';

  return (
    <div className="space-y-4">
      {/* Header with simple ON/OFF toggle + auto-save status */}
      <section className="squircle-surface p-5 flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div className="flex items-start gap-3">
          <div className="w-10 h-10 rounded-xl bg-[#89ff00]/10 border border-[#89ff00]/25 flex items-center justify-center shrink-0">
            <Mail className="w-5 h-5 text-[#89ff00]" />
          </div>
          <div>
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="text-sm font-semibold text-white">Auto Mail Acknowledgment</h2>
              <span
                className={`inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[11px] border ${
                  saveState === 'error'
                    ? 'bg-rose-500/10 border-rose-500/30 text-rose-300'
                    : saveState === 'saving'
                      ? 'bg-amber-500/10 border-amber-500/30 text-amber-200'
                      : 'bg-white/[0.04] border-white/10 text-slate-300'
                }`}
              >
                <span
                  className={`w-1.5 h-1.5 rounded-full ${
                    saveState === 'error'
                      ? 'bg-rose-400'
                      : saveState === 'saving'
                        ? 'bg-amber-400 animate-pulse'
                        : 'bg-[#89ff00]'
                  }`}
                />
                {saveState === 'error' ? 'Save failed' : saveState === 'saving' ? 'Saving…' : 'Auto-saved'}
              </span>
            </div>
            <p className="text-xs text-slate-400 mt-1">
              Changes save automatically. Automated/DMARC/system senders are ignored by default.
            </p>
          </div>
        </div>

        <button
          type="button"
          role="switch"
          aria-checked={isEnabled}
          aria-label="Toggle auto mail acknowledgment"
          disabled={loading}
          onClick={toggleEnabled}
          className={`inline-flex items-center gap-2.5 px-3 py-1.5 rounded-full border transition cursor-pointer shrink-0 disabled:opacity-50 ${
            isEnabled
              ? 'bg-[#89ff00]/15 border-[#89ff00]/40 text-white'
              : 'bg-white/[0.04] border-white/15 text-slate-400'
          }`}
        >
          <span className="text-xs font-semibold">{isEnabled ? 'ON' : 'OFF'}</span>
          <span
            className={`relative w-9 h-5 rounded-full transition-colors ${
              isEnabled ? 'bg-[#89ff00]' : 'bg-white/20'
            }`}
          >
            <span
              className={`absolute top-0.5 w-4 h-4 rounded-full bg-black transition-transform ${
                isEnabled ? 'left-4.5' : 'left-0.5'
              }`}
            />
          </span>
        </button>
      </section>

      <SubNavPills options={SUB_TABS} value={sub} onChange={setSub} />

      {/* TAB 0: BRANDED COMPOSE */}
      {sub === 'compose' && (
        <div className="grid grid-cols-1 xl:grid-cols-2 gap-4">
          <form onSubmit={handleSendCompose} className="squircle-surface p-5 space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                Send Branded Email
              </h3>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={handleCopyGmailSignature}
                  className="liquid-glass-pill inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-[11px] text-slate-200 cursor-pointer"
                >
                  <Copy className="w-3 h-3" />
                  Gmail Signature
                </button>
                <button
                  type="button"
                  onClick={handleCopyComposeHtml}
                  disabled={!composePreviewHtml}
                  className="liquid-glass-pill inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-[11px] text-slate-200 cursor-pointer disabled:opacity-40"
                >
                  <Copy className="w-3 h-3" />
                  Copy HTML
                </button>
              </div>
            </div>

            <div className="space-y-3">
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                <div>
                  <div className="flex items-center justify-between mb-1">
                    <label className="text-[11px] font-medium text-slate-400">To (comma-separated)</label>
                    <div className="flex items-center gap-2 text-[11px] text-slate-400">
                      <button
                        type="button"
                        onClick={() => setShowCc((v) => !v)}
                        className={`hover:text-white cursor-pointer ${showCc ? 'text-[#89ff00]' : ''}`}
                      >
                        Cc
                      </button>
                      <button
                        type="button"
                        onClick={() => setShowBcc((v) => !v)}
                        className={`hover:text-white cursor-pointer ${showBcc ? 'text-[#89ff00]' : ''}`}
                      >
                        Bcc
                      </button>
                      <button
                        type="button"
                        onClick={() => setShowReplyTo((v) => !v)}
                        className={`hover:text-white cursor-pointer ${showReplyTo ? 'text-[#89ff00]' : ''}`}
                      >
                        Reply-To
                      </button>
                    </div>
                  </div>
                  <input
                    type="text"
                    required
                    list="mail-contacts-datalist"
                    className={inputClass}
                    placeholder="recipient@example.com, other@example.com"
                    value={compose.to}
                    onChange={(e) => setCompose((p) => ({ ...p, to: e.target.value }))}
                  />
                  <datalist id="mail-contacts-datalist">
                    {contacts.filter((c) => !c.is_system).map((c) => (
                      <option key={c.email} value={c.email}>
                        {c.name || c.email}
                      </option>
                    ))}
                  </datalist>
                </div>
                <div>
                  <label className={labelClass}>From name</label>
                  <input
                    className={inputClass}
                    value={compose.from_name}
                    onChange={(e) => setCompose((p) => ({ ...p, from_name: e.target.value }))}
                  />
                </div>
              </div>

              {showCc && (
                <div>
                  <label className={labelClass}>Cc (comma-separated)</label>
                  <input
                    type="text"
                    list="mail-contacts-datalist"
                    className={inputClass}
                    placeholder="cc@example.com"
                    value={compose.cc}
                    onChange={(e) => setCompose((p) => ({ ...p, cc: e.target.value }))}
                  />
                </div>
              )}

              {showBcc && (
                <div>
                  <label className={labelClass}>Bcc (comma-separated)</label>
                  <input
                    type="text"
                    list="mail-contacts-datalist"
                    className={inputClass}
                    placeholder="bcc@example.com"
                    value={compose.bcc}
                    onChange={(e) => setCompose((p) => ({ ...p, bcc: e.target.value }))}
                  />
                </div>
              )}

              {showReplyTo && (
                <div>
                  <label className={labelClass}>Reply-To (optional override)</label>
                  <input
                    type="email"
                    className={inputClass}
                    placeholder={config.reply_to || 'me@faizal.uk'}
                    value={compose.reply_to}
                    onChange={(e) => setCompose((p) => ({ ...p, reply_to: e.target.value }))}
                  />
                </div>
              )}
            </div>

            <div>
              <label className={labelClass}>Subject</label>
              <input
                required
                className={inputClass}
                placeholder="Re: Your message"
                value={compose.subject}
                onChange={(e) => setCompose((p) => ({ ...p, subject: e.target.value }))}
              />
            </div>

            <div className="space-y-2">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <label className="text-[11px] font-medium text-slate-400">Message</label>
                <div className="flex flex-wrap items-center gap-1 p-1 rounded-xl bg-white/[0.04] border border-white/10">
                  {[
                    { id: 'undo', label: 'Undo', Icon: Undo2 },
                    { id: 'redo', label: 'Redo', Icon: Redo2 },
                    { id: 'bold', label: 'Bold', Icon: Bold },
                    { id: 'italic', label: 'Italic', Icon: Italic },
                    { id: 'underline', label: 'Underline', Icon: Underline },
                    { id: 'strike', label: 'Strikethrough', Icon: Strikethrough },
                    { id: 'heading', label: 'Heading', Icon: Heading2 },
                    { id: 'list', label: 'Bullet List', Icon: List },
                    { id: 'ordered', label: 'Numbered List', Icon: ListOrdered },
                    { id: 'quote', label: 'Quote', Icon: Quote },
                    { id: 'code', label: 'Code', Icon: Code },
                    { id: 'link', label: 'Insert Link', Icon: Link2 },
                    { id: 'clear', label: 'Clear Formatting', Icon: RemoveFormatting },
                  ].map(({ id, label, Icon }) => (
                    <button
                      key={id}
                      type="button"
                      title={label}
                      aria-label={label}
                      onClick={() => applyFormat(id)}
                      className="p-1.5 rounded-lg text-slate-300 hover:text-white hover:bg-white/10 transition cursor-pointer"
                    >
                      <Icon className="w-3.5 h-3.5" />
                    </button>
                  ))}
                  <div className="w-px h-4 bg-white/10 mx-0.5" />
                  <button
                    type="button"
                    title="Attach images or files"
                    onClick={() => fileInputRef.current?.click()}
                    className="inline-flex items-center gap-1 px-2 py-1 rounded-lg text-[11px] text-slate-200 hover:bg-white/10 transition cursor-pointer"
                  >
                    <Paperclip className="w-3.5 h-3.5 text-[#89ff00]" />
                    Attach
                  </button>
                  <input
                    ref={fileInputRef}
                    type="file"
                    multiple
                    onChange={handleFilesSelected}
                    className="hidden"
                  />
                </div>
              </div>
              <div
                ref={composeEditorRef}
                contentEditable
                suppressContentEditableWarning
                role="textbox"
                aria-multiline="true"
                aria-label="Email message body"
                onInput={syncEditorBody}
                onPaste={handleComposePaste}
                className="w-full min-h-[240px] max-h-[480px] overflow-y-auto px-3.5 py-3 rounded-xl bg-white/[0.04] border border-white/10 text-xs text-slate-100 leading-relaxed focus:outline-none focus:border-[#89ff00]/50 [&_h2]:text-base [&_h2]:font-bold [&_h2]:text-white [&_h2]:my-2 [&_ul]:list-disc [&_ul]:pl-5 [&_ul]:my-2 [&_blockquote]:border-l-2 [&_blockquote]:border-[#89ff00]/60 [&_blockquote]:pl-3 [&_blockquote]:my-2 [&_blockquote]:text-slate-300 [&_code]:font-mono-code [&_code]:bg-white/10 [&_code]:px-1.5 [&_code]:py-0.5 [&_code]:rounded [&_a]:text-[#89ff00] [&_a]:underline [&_p]:mb-2"
              />

              {attachments.length > 0 && (
                <div className="flex flex-wrap gap-2 pt-1">
                  {attachments.map((att) => (
                    <span
                      key={att.id}
                      className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-white/[0.06] border border-white/15 text-[11px] text-slate-200"
                    >
                      <Paperclip className="w-3 h-3 text-[#89ff00]" />
                      <span className="max-w-[160px] truncate">{att.filename}</span>
                      <span className="text-slate-400">({formatBytes(att.size)})</span>
                      <button
                        type="button"
                        onClick={() => setAttachments((prev) => prev.filter((x) => x.id !== att.id))}
                        aria-label={`Remove ${att.filename}`}
                        className="p-0.5 rounded-full hover:bg-white/15 text-slate-400 hover:text-white cursor-pointer"
                      >
                        <X className="w-3 h-3" />
                      </button>
                    </span>
                  ))}
                </div>
              )}
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div className="rounded-xl bg-white/[0.03] border border-white/10 p-3 space-y-2">
                <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={compose.show_badge}
                    onChange={(e) => setCompose((p) => ({ ...p, show_badge: e.target.checked }))}
                  />
                  Show header badge
                </label>
                {compose.show_badge && (
                  <input
                    className={inputClass}
                    value={compose.badge_text}
                    onChange={(e) => setCompose((p) => ({ ...p, badge_text: e.target.value }))}
                    placeholder="REPLY"
                  />
                )}
              </div>
              <div className="rounded-xl bg-white/[0.03] border border-white/10 p-3 space-y-2">
                <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={compose.show_hero}
                    onChange={(e) => setCompose((p) => ({ ...p, show_hero: e.target.checked }))}
                  />
                  Show hero image
                </label>
                {compose.show_hero && (
                  <input
                    className={inputClass}
                    value={compose.hero_banner_url}
                    onChange={(e) => setCompose((p) => ({ ...p, hero_banner_url: e.target.value }))}
                    placeholder={config.hero_banner_url || 'https://...'}
                  />
                )}
              </div>
            </div>

            <div className="flex items-center justify-between gap-2">
              <button
                type="button"
                onClick={() => {
                  setCompose((p) => ({
                    ...p,
                    to: '',
                    cc: '',
                    bcc: '',
                    reply_to: '',
                    subject: '',
                    body: 'Hi there,\n\n',
                  }));
                  if (composeEditorRef.current) composeEditorRef.current.innerHTML = '<p>Hi there,</p><p><br></p>';
                  inlineImagesRef.current.clear();
                  setAttachments([]);
                  onNotify?.('info', 'Draft cleared.');
                }}
                className="liquid-glass-pill inline-flex items-center gap-1.5 px-4 py-2 rounded-full text-xs text-slate-300 hover:text-rose-300 cursor-pointer"
              >
                <Trash2 className="w-3.5 h-3.5" />
                Discard
              </button>
              <button
                type="submit"
                disabled={sendingCompose}
                className="inline-flex items-center gap-1.5 px-5 py-2.5 rounded-full text-xs font-semibold bg-[#89ff00] text-black hover:bg-[#9eff2c] disabled:opacity-50 cursor-pointer"
              >
                <Send className="w-3.5 h-3.5" />
                {sendingCompose ? 'Sending…' : 'Send Branded Email'}
              </button>
            </div>
          </form>

          <section className="squircle-surface p-5 space-y-3">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Eye className="w-4 h-4 text-[#89ff00]" />
                <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                  Live Branded Preview
                </h3>
              </div>
              <button
                type="button"
                onClick={() => loadComposePreview(compose)}
                disabled={composePreviewLoading}
                className="liquid-glass-pill inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-[11px] text-slate-200 cursor-pointer"
              >
                <RefreshCw className={`w-3 h-3 ${composePreviewLoading ? 'animate-spin' : ''}`} />
                Refresh
              </button>
            </div>
            <div className="rounded-xl overflow-hidden border border-white/10 bg-[#0d0e12]">
              {composePreviewHtml ? (
                <iframe
                  title="Branded compose preview"
                  sandbox="allow-popups allow-popups-to-escape-sandbox"
                  srcDoc={composePreviewHtml}
                  className="w-full h-[540px] bg-white"
                />
              ) : (
                <div className="h-[540px] flex items-center justify-center text-xs text-slate-500">
                  Loading preview…
                </div>
              )}
            </div>
          </section>
        </div>
      )}

      {/* TAB 1: ACKNOWLEDGMENT EDITOR + LIVE PREVIEW */}
      {sub === 'composer' && (
        <div className="grid grid-cols-1 xl:grid-cols-2 gap-4">
          <div className="squircle-surface p-5 space-y-4">
            <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
              Sender & Acknowledgment Copy
            </h3>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div>
                <label className={labelClass}>From name</label>
                <input
                  className={inputClass}
                  value={config.from_name}
                  onChange={(e) => updateField('from_name', e.target.value)}
                />
              </div>
              <div>
                <label className={labelClass}>From email</label>
                <input
                  className={inputClass}
                  value={config.from_email}
                  onChange={(e) => updateField('from_email', e.target.value)}
                />
              </div>
              <div>
                <label className={labelClass}>Reply-To email</label>
                <input
                  className={inputClass}
                  value={config.reply_to}
                  onChange={(e) => updateField('reply_to', e.target.value)}
                />
              </div>
              <div>
                <label className={labelClass}>Response window badge</label>
                <input
                  className={inputClass}
                  value={config.response_window}
                  onChange={(e) => updateField('response_window', e.target.value)}
                  placeholder="1–2 DAYS"
                />
              </div>
            </div>

            <div>
              <label className={labelClass}>Hero banner URL</label>
              <input
                className={inputClass}
                value={config.hero_banner_url}
                onChange={(e) => updateField('hero_banner_url', e.target.value)}
              />
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div>
                <label className={labelClass}>Headline</label>
                <input
                  className={inputClass}
                  value={config.headline}
                  onChange={(e) => updateField('headline', e.target.value)}
                />
              </div>
              <div>
                <label className={labelClass}>Salutation</label>
                <input
                  className={inputClass}
                  value={config.salutation}
                  onChange={(e) => updateField('salutation', e.target.value)}
                />
              </div>
            </div>

            <div>
              <label className={labelClass}>Body paragraph</label>
              <textarea
                rows={3}
                className={inputClass}
                value={config.body_paragraph}
                onChange={(e) => updateField('body_paragraph', e.target.value)}
              />
            </div>

            <div>
              <label className={labelClass}>Callout message</label>
              <textarea
                rows={2}
                className={inputClass}
                value={config.callout_message}
                onChange={(e) => updateField('callout_message', e.target.value)}
              />
            </div>

            <div>
              <label className={labelClass}>Closing paragraph</label>
              <textarea
                rows={2}
                className={inputClass}
                value={config.closing_paragraph}
                onChange={(e) => updateField('closing_paragraph', e.target.value)}
              />
            </div>

            <div>
              <label className={labelClass}>Footer note</label>
              <input
                className={inputClass}
                value={config.footer_note}
                onChange={(e) => updateField('footer_note', e.target.value)}
              />
            </div>
          </div>

          <div className="space-y-4">
            <section className="squircle-surface p-5 space-y-3">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <Eye className="w-4 h-4 text-[#89ff00]" />
                  <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                    Live Preview
                  </h3>
                </div>
                <button
                  type="button"
                  onClick={() => loadPreview()}
                  disabled={previewLoading}
                  className="liquid-glass-pill inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-[11px] text-slate-200 cursor-pointer"
                >
                  <RefreshCw className={`w-3 h-3 ${previewLoading ? 'animate-spin' : ''}`} />
                  Refresh
                </button>
              </div>
              <div className="rounded-xl overflow-hidden border border-white/10 bg-[#0d0e12]">
                {previewHtml ? (
                  <iframe
                    title="Auto-reply preview"
                    sandbox="allow-popups allow-popups-to-escape-sandbox"
                    srcDoc={previewHtml}
                    className="w-full h-[500px] bg-white"
                  />
                ) : (
                  <div className="h-[500px] flex items-center justify-center text-xs text-slate-500">
                    Loading preview…
                  </div>
                )}
              </div>
            </section>

            <section className="squircle-surface p-5 space-y-3">
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                Send Test Acknowledgment
              </h3>
              <form onSubmit={handleSendTest} className="flex flex-col sm:flex-row gap-2">
                <input
                  type="email"
                  required
                  value={testTo}
                  onChange={(e) => setTestTo(e.target.value)}
                  placeholder="recipient@example.com"
                  className="liquid-glass-pill flex-1 px-4 py-2 rounded-full text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50"
                />
                <button
                  type="submit"
                  disabled={testing}
                  className="inline-flex items-center justify-center gap-1.5 px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] text-black hover:bg-[#9eff2c] disabled:opacity-50 cursor-pointer"
                >
                  <Send className="w-3.5 h-3.5" />
                  {testing ? 'Sending…' : 'Send Test'}
                </button>
              </form>
            </section>
          </div>
        </div>
      )}

      {/* TAB 2: CONTACT BOOK */}
      {sub === 'contacts' && (
        <section className="squircle-surface p-5 space-y-4">
          <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
            <div className="flex items-center gap-2">
              <Users className="w-4 h-4 text-[#89ff00]" />
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                Mail Contact Book ({contacts.length})
              </h3>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <div className="relative">
                <Search className="w-3.5 h-3.5 text-slate-500 absolute left-3 top-1/2 -translate-y-1/2" />
                <input
                  value={contactQuery}
                  onChange={(e) => setContactQuery(e.target.value)}
                  placeholder="Search email, name, tags…"
                  className="liquid-glass-pill pl-8 pr-3 py-1.5 rounded-full text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50"
                />
              </div>
              <button
                type="button"
                onClick={openAddContact}
                className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-semibold bg-[#89ff00] text-black hover:bg-[#9eff2c] cursor-pointer"
              >
                <Plus className="w-3.5 h-3.5" />
                Add Contact
              </button>
            </div>
          </div>

          <SubNavPills options={CONTACT_FILTERS} value={contactFilter} onChange={setContactFilter} />

          {contactsLoading ? (
            <div className="py-10 text-center text-xs text-slate-500">Loading contacts…</div>
          ) : contacts.length === 0 ? (
            <EmptyState
              icon={Users}
              title="No contacts found"
              description="Every incoming email address is automatically recorded here. You can also add contacts manually."
            />
          ) : (
            <div className="overflow-x-auto">
              <table className="w-full text-left border-collapse text-xs">
                <thead>
                  <tr className="border-b border-white/10 text-[11px] uppercase tracking-wider text-slate-500">
                    <th className="py-2 pr-3">Contact</th>
                    <th className="py-2 pr-3">Type</th>
                    <th className="py-2 pr-3">Auto-Reply</th>
                    <th className="py-2 pr-3">Received / Replied</th>
                    <th className="py-2 pr-3">Last Seen</th>
                    <th className="py-2 text-right">Actions</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-white/[0.06]">
                  {contacts.map((c) => (
                    <tr key={c.email} className="text-slate-300">
                      <td className="py-2.5 pr-3">
                        <div className="font-medium text-white">{c.name || c.email}</div>
                        {c.name && <div className="text-[11px] font-mono-code text-slate-400">{c.email}</div>}
                        {c.tags && (
                          <div className="text-[10px] text-[#89ff00]/80 mt-0.5">{c.tags}</div>
                        )}
                      </td>
                      <td className="py-2.5 pr-3">
                        <span
                          className={`px-2 py-0.5 rounded-full text-[11px] border ${
                            c.is_system
                              ? 'bg-amber-500/10 border-amber-500/25 text-amber-200'
                              : 'bg-sky-500/10 border-sky-500/25 text-sky-200'
                          }`}
                        >
                          {c.is_system ? 'System' : 'Person'}
                        </span>
                      </td>
                      <td className="py-2.5 pr-3">
                        <button
                          type="button"
                          onClick={() => handleToggleContactReply(c)}
                          title="Click to cycle: Auto → Never → Always"
                          className={`px-2.5 py-0.5 rounded-full text-[11px] font-medium border cursor-pointer transition ${modeBadgeClasses(c.auto_reply_mode)}`}
                        >
                          {modeLabel(c.auto_reply_mode)}
                        </button>
                      </td>
                      <td className="py-2.5 pr-3 font-mono-code text-slate-400">
                        {c.received_count} / {c.replied_count}
                      </td>
                      <td className="py-2.5 pr-3 whitespace-nowrap text-slate-400">
                        {formatDate(c.last_seen_at)}
                      </td>
                      <td className="py-2.5 text-right">
                        <div className="inline-flex items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() => openEditContact(c)}
                            title="View / Edit"
                            className="p-1.5 rounded-lg hover:bg-white/10 text-slate-300 hover:text-white cursor-pointer"
                          >
                            <Pencil className="w-3.5 h-3.5" />
                          </button>
                          <ConfirmButton
                            label="Delete"
                            confirmLabel="Confirm"
                            icon={Trash2}
                            onConfirm={() => handleDeleteContact(c.email)}
                          />
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}

          {/* Add / View / Edit Contact Drawer Modal */}
          {editingContact && (
            <div className="fixed inset-0 z-[120] flex items-center justify-center bg-black/75 backdrop-blur-sm pt-20 pb-24 px-4 overflow-y-auto">
              <form
                onSubmit={handleSaveContact}
                className="squircle-surface w-full max-w-md max-h-[calc(100vh-11rem)] overflow-y-auto p-5 space-y-4 border border-white/15 my-auto"
              >
                <div className="flex items-center justify-between">
                  <h4 className="text-sm font-semibold text-white">
                    {editingContact.isNew ? 'Add Contact' : 'View / Edit Contact'}
                  </h4>
                  <button
                    type="button"
                    onClick={() => setEditingContact(null)}
                    className="p-1 rounded-lg hover:bg-white/10 text-slate-400 hover:text-white cursor-pointer"
                  >
                    <X className="w-4 h-4" />
                  </button>
                </div>

                <div>
                  <label className={labelClass}>Email address</label>
                  <input
                    type="email"
                    required
                    disabled={!editingContact.isNew}
                    className={`${inputClass} disabled:opacity-60`}
                    value={contactForm.email}
                    onChange={(e) => setContactForm((p) => ({ ...p, email: e.target.value }))}
                  />
                </div>
                <div>
                  <label className={labelClass}>Name</label>
                  <input
                    className={inputClass}
                    value={contactForm.name}
                    onChange={(e) => setContactForm((p) => ({ ...p, name: e.target.value }))}
                    placeholder="Optional display name"
                  />
                </div>
                <div>
                  <label className={labelClass}>Auto-Reply Mode</label>
                  <select
                    className={inputClass}
                    value={contactForm.auto_reply_mode}
                    onChange={(e) => setContactForm((p) => ({ ...p, auto_reply_mode: e.target.value }))}
                  >
                    <option value="auto">Auto (respect rules & cooldown)</option>
                    <option value="always">Always reply (override rules)</option>
                    <option value="never">Never reply (ignore sender)</option>
                  </select>
                </div>
                <div>
                  <label className={labelClass}>Tags (comma-separated)</label>
                  <input
                    className={inputClass}
                    value={contactForm.tags}
                    onChange={(e) => setContactForm((p) => ({ ...p, tags: e.target.value }))}
                    placeholder="client, friend, vendor"
                  />
                </div>
                <div>
                  <label className={labelClass}>Notes</label>
                  <textarea
                    rows={3}
                    className={inputClass}
                    value={contactForm.notes}
                    onChange={(e) => setContactForm((p) => ({ ...p, notes: e.target.value }))}
                  />
                </div>

                {!editingContact.isNew && (
                  <div className="rounded-xl bg-white/[0.03] border border-white/10 p-3 text-[11px] text-slate-400 space-y-1">
                    <div>Received: <span className="text-slate-200">{editingContact.received_count}</span> · Replied: <span className="text-slate-200">{editingContact.replied_count}</span></div>
                    <div>Last subject: <span className="text-slate-200">{editingContact.last_subject || '—'}</span></div>
                    <div>Last seen: <span className="text-slate-200">{formatDate(editingContact.last_seen_at)}</span></div>
                    <div>Last replied: <span className="text-slate-200">{formatDate(editingContact.last_replied_at)}</span></div>
                  </div>
                )}

                <div className="flex items-center justify-end gap-2 pt-1">
                  <button
                    type="button"
                    onClick={() => setEditingContact(null)}
                    className="liquid-glass-pill px-4 py-2 rounded-full text-xs text-slate-300 cursor-pointer"
                  >
                    Cancel
                  </button>
                  <button
                    type="submit"
                    disabled={savingContact}
                    className="px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] text-black hover:bg-[#9eff2c] disabled:opacity-50 cursor-pointer"
                  >
                    {savingContact ? 'Saving…' : 'Save Contact'}
                  </button>
                </div>
              </form>
            </div>
          )}
        </section>
      )}

      {/* TAB 3: RULES & FILTERS */}
      {sub === 'filters' && (
        <section className="squircle-surface p-5 space-y-4">
          <div className="flex items-center gap-2">
            <Shield className="w-4 h-4 text-[#89ff00]" />
            <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
              Cooldown & Filtering Rules
            </h3>
          </div>
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <div>
              <label className={labelClass}>Cooldown window (days)</label>
              <input
                type="number"
                min="0"
                max="365"
                className={inputClass}
                value={config.cooldown_days}
                onChange={(e) => updateField('cooldown_days', e.target.value)}
              />
            </div>
            <label className="flex items-center gap-2.5 p-3 rounded-xl bg-white/[0.03] border border-white/10 text-xs text-slate-200 cursor-pointer">
              <input
                type="checkbox"
                checked={String(config.suppress_self).toLowerCase() === 'true'}
                onChange={(e) => updateField('suppress_self', e.target.checked ? 'true' : 'false')}
              />
              Suppress self-sent emails
            </label>
            <label className="flex items-center gap-2.5 p-3 rounded-xl bg-white/[0.03] border border-white/10 text-xs text-slate-200 cursor-pointer">
              <input
                type="checkbox"
                checked={String(config.suppress_bulk).toLowerCase() === 'true'}
                onChange={(e) => updateField('suppress_bulk', e.target.checked ? 'true' : 'false')}
              />
              Suppress bulk / automated lists
            </label>
          </div>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className={labelClass}>Whitelist (one email or domain per line)</label>
              <textarea
                rows={5}
                className={inputClass}
                value={config.whitelist}
                onChange={(e) => updateField('whitelist', e.target.value)}
                placeholder="Leave empty to allow all non-excluded senders"
              />
            </div>
            <div>
              <label className={labelClass}>Blacklist / never reply (one email or domain per line)</label>
              <textarea
                rows={5}
                className={inputClass}
                value={config.blacklist}
                onChange={(e) => updateField('blacklist', e.target.value)}
                placeholder="noreply@example.com&#10;@stalwart.email"
              />
            </div>
          </div>
        </section>
      )}

      {/* TAB 4: LOGS & COOLDOWNS */}
      {sub === 'logs' && (
        <section className="squircle-surface p-5 space-y-4">
          <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
            <div className="flex items-center gap-2">
              <CheckCircle2 className="w-4 h-4 text-[#89ff00]" />
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                Recent Auto-Responder Activity
              </h3>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={loadLogs}
                className="liquid-glass-pill inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs text-slate-200 cursor-pointer"
              >
                <RefreshCw className="w-3.5 h-3.5" />
                Refresh
              </button>
              <ConfirmButton
                label="Clear All Cooldowns"
                confirmLabel="Confirm Clear"
                disabled={clearing}
                onConfirm={() => handleClearCooldown(null)}
              />
            </div>
          </div>

          {logs.length === 0 ? (
            <EmptyState
              icon={Mail}
              title="No auto-responder logs yet"
              description="Incoming messages processed by the Stalwart auto-responder will appear here."
            />
          ) : (
            <div className="overflow-x-auto">
              <table className="w-full text-left border-collapse text-xs">
                <thead>
                  <tr className="border-b border-white/10 text-[11px] uppercase tracking-wider text-slate-500">
                    <th className="py-2 pr-3">Time</th>
                    <th className="py-2 pr-3">Sender</th>
                    <th className="py-2 pr-3">Subject</th>
                    <th className="py-2 pr-3">Action</th>
                    <th className="py-2 pr-3">Replies</th>
                    <th className="py-2 text-right">Cooldown</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-white/[0.06]">
                  {logs.map((row) => (
                    <tr key={row.id} className="text-slate-300">
                      <td className="py-2.5 pr-3 whitespace-nowrap text-slate-400">
                        {formatDate(row.created_at)}
                      </td>
                      <td className="py-2.5 pr-3 font-mono-code text-slate-100">
                        {row.sender_email}
                      </td>
                      <td className="py-2.5 pr-3 max-w-[260px] truncate">
                        {row.subject || '—'}
                      </td>
                      <td className="py-2.5 pr-3">
                        <span className="px-2 py-0.5 rounded-full bg-white/[0.06] border border-white/10 text-[11px]">
                          {row.action}
                        </span>
                      </td>
                      <td className="py-2.5 pr-3 text-slate-400">{row.reply_count ?? 0}</td>
                      <td className="py-2.5 text-right">
                        <button
                          type="button"
                          onClick={() => handleClearCooldown(row.sender_email)}
                          disabled={clearing}
                          title={`Clear cooldown for ${row.sender_email}`}
                          className="inline-flex items-center gap-1 px-2 py-1 rounded-lg hover:bg-white/10 text-slate-400 hover:text-white cursor-pointer"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>
      )}
    </div>
  );
}
