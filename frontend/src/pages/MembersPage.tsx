import React, { useCallback, useEffect, useState } from "react";
import {
  CreditCard,
  Download,
  FolderPlus,
  Plus,
  Radio,
  Search,
  Trash2,
  Upload,
} from "lucide-react";
import { ModalDialog } from "../components/ModalDialog";
import { useApp } from "../context/AppContext";
import { api, formatErrorMessage } from "../lib/api";
import type {
  CsvImportResponse,
  DevicePublic,
  GroupPublic,
  MemberPublic,
  MemberStatus,
  MetadataValue,
} from "../types/api";

export function MembersPage() {
  const { publicSettings, fullSettings, lastEnrollmentCapture, clearLastEnrollmentCapture } =
    useApp();
  const terms = publicSettings.terminology;
  const customFields = fullSettings?.custom_fields ?? [];

  const [members, setMembers] = useState<MemberPublic[]>([]);
  const [total, setTotal] = useState(0);
  const [groups, setGroups] = useState<GroupPublic[]>([]);
  const [devices, setDevices] = useState<DevicePublic[]>([]);
  const [query, setQuery] = useState("");
  const [statusFilter, setStatusFilter] = useState("");
  const [groupFilter, setGroupFilter] = useState("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // Member create/edit modal
  const [memberModalOpen, setMemberModalOpen] = useState(false);
  const [editingMember, setEditingMember] = useState<MemberPublic | null>(null);
  const [formFullName, setFormFullName] = useState("");
  const [formExternalId, setFormExternalId] = useState("");
  const [formEmail, setFormEmail] = useState("");
  const [formStatus, setFormStatus] = useState<MemberStatus>("active");
  const [formGroupIds, setFormGroupIds] = useState<string[]>([]);
  const [formMeta, setFormMeta] = useState<Record<string, MetadataValue>>({});
  const [savingMember, setSavingMember] = useState(false);

  // Card enrollment modal
  const [cardModalMember, setCardModalMember] = useState<MemberPublic | null>(null);
  const [cardUid, setCardUid] = useState("");
  const [cardLabel, setCardLabel] = useState("");
  const [enrollDeviceId, setEnrollDeviceId] = useState("");
  const [enrollCountdown, setEnrollCountdown] = useState(0);
  const [savingCard, setSavingCard] = useState(false);

  // Groups modal
  const [groupsModalOpen, setGroupsModalOpen] = useState(false);
  const [newGroupName, setNewGroupName] = useState("");
  const [newGroupDesc, setNewGroupDesc] = useState("");

  // CSV Import modal
  const [csvModalOpen, setCsvModalOpen] = useState(false);
  const [csvText, setCsvText] = useState("");
  const [csvResult, setCsvResult] = useState<CsvImportResponse | null>(null);
  const [importingCsv, setImportingCsv] = useState(false);

  const loadAll = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [mRes, gRes, dRes] = await Promise.all([
        api.listMembers({
          q: query || undefined,
          status: statusFilter || undefined,
          group_id: groupFilter || undefined,
          limit: 100,
        }),
        api.listGroups(),
        api.listDevices(),
      ]);
      setMembers(mRes.items);
      setTotal(mRes.total);
      setGroups(gRes);
      const activeDevs = dRes.filter((d) => d.status === "active");
      setDevices(activeDevs);
      if (activeDevs.length > 0 && !enrollDeviceId) {
        setEnrollDeviceId(activeDevs[0].id);
      }
    } catch (err) {
      setError(formatErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [query, statusFilter, groupFilter, enrollDeviceId]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void loadAll();
    }, 180);
    return () => window.clearTimeout(timer);
  }, [loadAll]);

  // Enrollment countdown timer
  useEffect(() => {
    if (enrollCountdown <= 0) return;
    const t = window.setInterval(() => {
      setEnrollCountdown((c) => (c <= 1 ? 0 : c - 1));
    }, 1000);
    return () => window.clearInterval(t);
  }, [enrollCountdown]);

  // Auto-fill card UID from WebSocket enrollment capture
  useEffect(() => {
    if (!lastEnrollmentCapture || !cardModalMember) return;
    if (!enrollDeviceId || lastEnrollmentCapture.device_id === enrollDeviceId) {
      setCardUid(lastEnrollmentCapture.uid);
      setEnrollCountdown(0);
      clearLastEnrollmentCapture();
    }
  }, [lastEnrollmentCapture, cardModalMember, enrollDeviceId, clearLastEnrollmentCapture]);

  const openCreateMember = () => {
    setEditingMember(null);
    setFormFullName("");
    setFormExternalId("");
    setFormEmail("");
    setFormStatus("active");
    setFormGroupIds([]);
    setFormMeta({});
    setMemberModalOpen(true);
  };

  const openEditMember = (m: MemberPublic) => {
    setEditingMember(m);
    setFormFullName(m.full_name);
    setFormExternalId(m.external_id ?? "");
    setFormEmail(m.email ?? "");
    setFormStatus(m.status);
    setFormGroupIds(m.groups.map((g) => g.id));
    setFormMeta({ ...m.metadata });
    setMemberModalOpen(true);
  };

  const handleSaveMember = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setSavingMember(true);
    setError(null);
    try {
      if (editingMember) {
        await api.updateMember(editingMember.id, {
          full_name: formFullName.trim(),
          external_id: formExternalId.trim() || null,
          email: formEmail.trim() || null,
          status: formStatus,
          group_ids: formGroupIds,
          metadata: formMeta,
        });
      } else {
        await api.createMember({
          full_name: formFullName.trim(),
          external_id: formExternalId.trim() || null,
          email: formEmail.trim() || null,
          status: formStatus,
          group_ids: formGroupIds,
          metadata: formMeta,
        });
      }
      setMemberModalOpen(false);
      await loadAll();
    } catch (err) {
      setError(formatErrorMessage(err));
    } finally {
      setSavingMember(false);
    }
  };

  const handleToggleMemberStatus = async (m: MemberPublic) => {
    const next: MemberStatus = m.status === "active" ? "suspended" : "active";
    try {
      await api.updateMember(m.id, { status: next });
      await loadAll();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleDeleteMember = async (m: MemberPublic) => {
    if (!window.confirm(`Delete ${terms.member_singular.toLowerCase()} "${m.full_name}"?`)) {
      return;
    }
    try {
      await api.deleteMember(m.id);
      await loadAll();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const refreshCardModalMember = async (memberId: string) => {
    const updated = await api.getMember(memberId);
    setCardModalMember(updated);
    await loadAll();
  };

  const handleStartTapEnroll = async () => {
    if (!enrollDeviceId) return;
    setError(null);
    try {
      clearLastEnrollmentCapture();
      await api.startEnrollMode(enrollDeviceId, 30);
      setEnrollCountdown(30);
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleEnrollCard = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (!cardModalMember) return;
    setSavingCard(true);
    setError(null);
    try {
      await api.enrollCard(cardModalMember.id, {
        uid: cardUid.trim(),
        label: cardLabel.trim() || null,
      });
      setCardUid("");
      setCardLabel("");
      await refreshCardModalMember(cardModalMember.id);
    } catch (err) {
      setError(formatErrorMessage(err));
    } finally {
      setSavingCard(false);
    }
  };

  const handleToggleCardActive = async (cardId: string, currentActive: boolean) => {
    if (!cardModalMember) return;
    try {
      await api.updateCard(cardId, { is_active: !currentActive });
      await refreshCardModalMember(cardModalMember.id);
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleDeleteCard = async (cardId: string) => {
    if (!cardModalMember) return;
    try {
      await api.deleteCard(cardId);
      await refreshCardModalMember(cardModalMember.id);
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleCreateGroup = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (!newGroupName.trim()) return;
    try {
      await api.createGroup({
        name: newGroupName.trim(),
        description: newGroupDesc.trim() || null,
      });
      setNewGroupName("");
      setNewGroupDesc("");
      await loadAll();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleDeleteGroup = async (gid: string) => {
    try {
      await api.deleteGroup(gid);
      await loadAll();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleCsvFileSelect = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const text = await file.text();
    setCsvText(text);
  };

  const handleImportCsv = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setImportingCsv(true);
    setCsvResult(null);
    setError(null);
    try {
      const res = await api.importMembersCsv(csvText);
      setCsvResult(res);
      await loadAll();
    } catch (err) {
      setError(formatErrorMessage(err));
    } finally {
      setImportingCsv(false);
    }
  };

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">
            {terms.member_plural} &amp; {terms.card_plural}
          </h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            {total} {terms.member_plural.toLowerCase()} • Manage profiles, {terms.group_plural.toLowerCase()} &amp; RFID {terms.card_plural.toLowerCase()}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => setGroupsModalOpen(true)}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm font-medium shadow-xs hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-900 dark:hover:bg-slate-800"
          >
            <FolderPlus className="h-4 w-4" />
            <span>{terms.group_plural}</span>
          </button>

          <a
            href={api.exportMembersCsvUrl()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm font-medium shadow-xs hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-900 dark:hover:bg-slate-800"
          >
            <Download className="h-4 w-4" />
            <span>Export CSV</span>
          </a>

          <button
            type="button"
            onClick={() => {
              setCsvResult(null);
              setCsvModalOpen(true);
            }}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm font-medium shadow-xs hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-900 dark:hover:bg-slate-800"
          >
            <Upload className="h-4 w-4" />
            <span>Import CSV</span>
          </button>

          <button
            type="button"
            onClick={openCreateMember}
            className="inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-sm font-semibold text-white shadow-xs hover:opacity-95"
            style={{ backgroundColor: "var(--accent)" }}
          >
            <Plus className="h-4 w-4" />
            <span>Add {terms.member_singular}</span>
          </button>
        </div>
      </div>

      {error && (
        <div
          role="alert"
          className="rounded-xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-900 dark:bg-rose-950/60 dark:text-rose-300"
        >
          {error}
        </div>
      )}

      {/* Search & Filters */}
      <div className="grid grid-cols-1 gap-3 rounded-2xl border border-slate-200 bg-white p-3.5 shadow-xs sm:grid-cols-3 dark:border-slate-800 dark:bg-slate-900">
        <div className="relative">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={`Search ${terms.member_plural.toLowerCase()}...`}
            className="w-full rounded-xl border border-slate-200 bg-slate-50 py-2 pl-9 pr-3 text-sm outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-950"
          />
        </div>

        <select
          aria-label="Filter by status"
          value={statusFilter}
          onChange={(e) => setStatusFilter(e.target.value)}
          className="rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-950"
        >
          <option value="">All statuses</option>
          <option value="active">Active</option>
          <option value="suspended">Suspended</option>
        </select>

        <select
          aria-label={`Filter by ${terms.group_singular}`}
          value={groupFilter}
          onChange={(e) => setGroupFilter(e.target.value)}
          className="rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-blue-500 dark:border-slate-700 dark:bg-slate-950"
        >
          <option value="">All {terms.group_plural.toLowerCase()}</option>
          {groups.map((g) => (
            <option key={g.id} value={g.id}>
              {g.name} ({g.member_count})
            </option>
          ))}
        </select>
      </div>

      {/* Responsive Members Table */}
      <div className="overflow-hidden rounded-2xl border border-slate-200 bg-white shadow-xs dark:border-slate-800 dark:bg-slate-900">
        <div
          tabIndex={0}
          role="region"
          aria-label={`${terms.member_plural} table`}
          className="max-h-[65vh] overflow-auto"
        >
          <table className="w-full border-collapse text-left text-sm">
            <thead className="sticky top-0 z-10 border-b border-slate-200 bg-slate-50 text-xs font-semibold uppercase tracking-wider text-slate-500 dark:border-slate-800 dark:bg-slate-800/90 dark:text-slate-300">
              <tr>
                <th scope="col" className="px-4 py-3">
                  {terms.member_singular}
                </th>
                <th scope="col" className="px-4 py-3">
                  ID / Email
                </th>
                <th scope="col" className="px-4 py-3">
                  {terms.group_plural}
                </th>
                <th scope="col" className="px-4 py-3">
                  {terms.card_plural}
                </th>
                {customFields.slice(0, 3).map((cf) => (
                  <th key={cf.key} scope="col" className="px-4 py-3">
                    {cf.label}
                  </th>
                ))}
                <th scope="col" className="px-4 py-3">
                  Status
                </th>
                <th scope="col" className="px-4 py-3 text-right">
                  Actions
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
              {loading && members.length === 0 ? (
                <tr>
                  <td
                    colSpan={6 + Math.min(3, customFields.length)}
                    className="px-4 py-8 text-center text-slate-500"
                  >
                    Loading...
                  </td>
                </tr>
              ) : members.length === 0 ? (
                <tr>
                  <td
                    colSpan={6 + Math.min(3, customFields.length)}
                    className="px-4 py-8 text-center text-slate-500"
                  >
                    No {terms.member_plural.toLowerCase()} match your filters.
                  </td>
                </tr>
              ) : (
                members.map((m) => (
                  <tr
                    key={m.id}
                    className="transition hover:bg-slate-50/70 dark:hover:bg-slate-800/40"
                  >
                    <th scope="row" className="px-4 py-3 font-semibold whitespace-nowrap">
                      {m.full_name}
                    </th>
                    <td className="px-4 py-3 text-xs text-slate-500 dark:text-slate-400">
                      <div>{m.external_id || "—"}</div>
                      <div className="truncate max-w-[180px]">{m.email || ""}</div>
                    </td>
                    <td className="px-4 py-3">
                      <div className="flex flex-wrap gap-1">
                        {m.groups.length === 0 ? (
                          <span className="text-xs text-slate-400">None</span>
                        ) : (
                          m.groups.map((g) => (
                            <span
                              key={g.id}
                              className="rounded-md bg-slate-100 px-2 py-0.5 text-xs font-medium dark:bg-slate-800"
                            >
                              {g.name}
                            </span>
                          ))
                        )}
                      </div>
                    </td>
                    <td className="px-4 py-3">
                      <button
                        type="button"
                        onClick={() => {
                          setCardUid("");
                          setCardLabel("");
                          setCardModalMember(m);
                        }}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 px-2.5 py-1 text-xs font-medium hover:bg-slate-50 dark:border-slate-700 dark:hover:bg-slate-800"
                      >
                        <CreditCard className="h-3.5 w-3.5" />
                        <span>
                          {m.cards.length}{" "}
                          {m.cards.length === 1
                            ? terms.card_singular.toLowerCase()
                            : terms.card_plural.toLowerCase()}
                        </span>
                      </button>
                    </td>
                    {customFields.slice(0, 3).map((cf) => {
                      const val = m.metadata[cf.key];
                      return (
                        <td key={cf.key} className="px-4 py-3 text-xs">
                          {val === undefined || val === null ? "—" : String(val)}
                        </td>
                      );
                    })}
                    <td className="px-4 py-3">
                      <button
                        type="button"
                        onClick={() => void handleToggleMemberStatus(m)}
                        className={`rounded-full px-2.5 py-0.5 text-xs font-semibold capitalize ${
                          m.status === "active"
                            ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300"
                            : "bg-rose-100 text-rose-800 dark:bg-rose-950 dark:text-rose-300"
                        }`}
                      >
                        {m.status}
                      </button>
                    </td>
                    <td className="px-4 py-3 text-right whitespace-nowrap space-x-2">
                      <button
                        type="button"
                        onClick={() => openEditMember(m)}
                        className="text-xs font-medium hover:underline"
                        style={{ color: "var(--accent)" }}
                      >
                        Edit
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleDeleteMember(m)}
                        className="text-xs font-medium text-rose-600 hover:underline dark:text-rose-400"
                      >
                        Delete
                      </button>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* Create/Edit Member Modal */}
      <ModalDialog
        open={memberModalOpen}
        onClose={() => setMemberModalOpen(false)}
        title={
          editingMember
            ? `Edit ${terms.member_singular}`
            : `Add ${terms.member_singular}`
        }
      >
        <form onSubmit={handleSaveMember} className="space-y-4">
          <div>
            <label htmlFor="m-fullname" className="mb-1 block text-sm font-medium">
              Full Name *
            </label>
            <input
              id="m-fullname"
              type="text"
              required
              value={formFullName}
              onChange={(e) => setFormFullName(e.target.value)}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div>
              <label htmlFor="m-extid" className="mb-1 block text-sm font-medium">
                External ID
              </label>
              <input
                id="m-extid"
                type="text"
                value={formExternalId}
                onChange={(e) => setFormExternalId(e.target.value)}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
            <div>
              <label htmlFor="m-email" className="mb-1 block text-sm font-medium">
                Email
              </label>
              <input
                id="m-email"
                type="email"
                value={formEmail}
                onChange={(e) => setFormEmail(e.target.value)}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
          </div>

          <div>
            <label htmlFor="m-status" className="mb-1 block text-sm font-medium">
              Status
            </label>
            <select
              id="m-status"
              value={formStatus}
              onChange={(e) => setFormStatus(e.target.value as MemberStatus)}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            >
              <option value="active">Active</option>
              <option value="suspended">Suspended</option>
            </select>
          </div>

          {groups.length > 0 && (
            <div>
              <span className="mb-1.5 block text-sm font-medium">{terms.group_plural}</span>
              <div className="flex flex-wrap gap-2">
                {groups.map((g) => {
                  const checked = formGroupIds.includes(g.id);
                  return (
                    <label
                      key={g.id}
                      className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-slate-200 px-2.5 py-1 text-xs font-medium dark:border-slate-700"
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() =>
                          setFormGroupIds((prev) =>
                            checked ? prev.filter((id) => id !== g.id) : [...prev, g.id]
                          )
                        }
                      />
                      <span>{g.name}</span>
                    </label>
                  );
                })}
              </div>
            </div>
          )}

          {customFields.length > 0 && (
            <div className="space-y-3 border-t border-slate-200 pt-3 dark:border-slate-800">
              <p className="text-xs font-semibold uppercase tracking-wider text-slate-500">
                Custom Fields
              </p>
              {customFields.map((cf) => {
                const val = formMeta[cf.key];
                return (
                  <div key={cf.key}>
                    <label
                      htmlFor={`cf-${cf.key}`}
                      className="mb-1 block text-sm font-medium"
                    >
                      {cf.label} {cf.required ? "*" : ""}
                    </label>

                    {cf.field_type === "boolean" ? (
                      <input
                        id={`cf-${cf.key}`}
                        type="checkbox"
                        checked={Boolean(val)}
                        onChange={(e) =>
                          setFormMeta((prev) => ({ ...prev, [cf.key]: e.target.checked }))
                        }
                        className="h-4 w-4"
                      />
                    ) : cf.field_type === "select" ? (
                      <select
                        id={`cf-${cf.key}`}
                        required={cf.required}
                        value={typeof val === "string" ? val : ""}
                        onChange={(e) =>
                          setFormMeta((prev) => ({ ...prev, [cf.key]: e.target.value }))
                        }
                        className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
                      >
                        <option value="">Select...</option>
                        {cf.options.map((opt) => (
                          <option key={opt} value={opt}>
                            {opt}
                          </option>
                        ))}
                      </select>
                    ) : (
                      <input
                        id={`cf-${cf.key}`}
                        type={
                          cf.field_type === "number"
                            ? "number"
                            : cf.field_type === "date"
                              ? "date"
                              : "text"
                        }
                        required={cf.required}
                        value={val === undefined || val === null ? "" : String(val)}
                        onChange={(e) => {
                          const raw = e.target.value;
                          setFormMeta((prev) => ({
                            ...prev,
                            [cf.key]:
                              cf.field_type === "number"
                                ? raw === ""
                                  ? null
                                  : Number(raw)
                                : raw,
                          }));
                        }}
                        className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
                      />
                    )}
                  </div>
                );
              })}
            </div>
          )}

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setMemberModalOpen(false)}
              className="rounded-xl border border-slate-200 px-4 py-2 text-sm font-medium dark:border-slate-700"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={savingMember}
              className="rounded-xl px-4 py-2 text-sm font-semibold text-white"
              style={{ backgroundColor: "var(--accent)" }}
            >
              {savingMember ? "Saving..." : "Save"}
            </button>
          </div>
        </form>
      </ModalDialog>

      {/* Card Enrollment Modal with Tap-to-Enroll */}
      <ModalDialog
        open={cardModalMember !== null}
        onClose={() => {
          setEnrollCountdown(0);
          setCardModalMember(null);
        }}
        title={`${terms.card_plural} — ${cardModalMember?.full_name ?? ""}`}
      >
        {cardModalMember && (
          <div className="space-y-5">
            {/* Existing Cards */}
            <div className="space-y-2">
              <h2 className="text-xs font-semibold uppercase tracking-wider text-slate-500">
                Enrolled {terms.card_plural}
              </h2>
              {cardModalMember.cards.length === 0 ? (
                <p className="text-sm text-slate-500">
                  No {terms.card_plural.toLowerCase()} enrolled yet.
                </p>
              ) : (
                <ul className="divide-y divide-slate-200 rounded-xl border border-slate-200 dark:divide-slate-800 dark:border-slate-800">
                  {cardModalMember.cards.map((c) => (
                    <li
                      key={c.id}
                      className="flex items-center justify-between gap-2 px-3 py-2.5 text-sm"
                    >
                      <div>
                        <span className="font-mono font-semibold">{c.uid_masked}</span>
                        {c.label && (
                          <span className="ml-2 text-xs text-slate-500">({c.label})</span>
                        )}
                      </div>
                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          onClick={() => void handleToggleCardActive(c.id, c.is_active)}
                          className={`rounded-full px-2 py-0.5 text-xs font-semibold ${
                            c.is_active
                              ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300"
                              : "bg-slate-200 text-slate-700 dark:bg-slate-800 dark:text-slate-300"
                          }`}
                        >
                          {c.is_active ? "Active" : "Disabled"}
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleDeleteCard(c.id)}
                          aria-label="Remove card"
                          className="rounded-lg p-1 text-rose-600 hover:bg-rose-50 dark:text-rose-400 dark:hover:bg-rose-950/50"
                        >
                          <Trash2 className="h-4 w-4" />
                        </button>
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </div>

            {/* Tap Card to Enroll */}
            <div className="rounded-xl border border-slate-200 bg-slate-50 p-3.5 dark:border-slate-800 dark:bg-slate-950">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="text-xs font-semibold uppercase tracking-wider text-slate-500">
                  Tap {terms.card_singular} to Enroll
                </span>
                {enrollCountdown > 0 && (
                  <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-amber-600 dark:text-amber-400">
                    <Radio className="h-3.5 w-3.5 animate-pulse" />
                    Waiting for tap ({enrollCountdown}s)
                  </span>
                )}
              </div>

              <div className="mt-2.5 flex flex-wrap gap-2">
                <select
                  aria-label="Select reader for enrollment"
                  value={enrollDeviceId}
                  onChange={(e) => setEnrollDeviceId(e.target.value)}
                  className="min-w-[180px] flex-1 rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-900"
                >
                  {devices.length === 0 ? (
                    <option value="">No active readers</option>
                  ) : (
                    devices.map((d) => (
                      <option key={d.id} value={d.id}>
                        {d.name}
                      </option>
                    ))
                  )}
                </select>
                <button
                  type="button"
                  disabled={!enrollDeviceId || enrollCountdown > 0}
                  onClick={() => void handleStartTapEnroll()}
                  className="inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-sm font-semibold text-white disabled:opacity-60"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  <Radio className="h-4 w-4" />
                  <span>
                    {enrollCountdown > 0 ? "Listening..." : `Tap ${terms.card_singular} to Enroll`}
                  </span>
                </button>
              </div>
            </div>

            {/* Enroll Form */}
            <form onSubmit={handleEnrollCard} className="space-y-3">
              <div>
                <label htmlFor="card-uid-input" className="mb-1 block text-sm font-medium">
                  {terms.card_singular} UID (Hex) *
                </label>
                <input
                  id="card-uid-input"
                  type="text"
                  required
                  value={cardUid}
                  onChange={(e) => setCardUid(e.target.value)}
                  placeholder="04:A1:B2:C3"
                  className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono text-sm dark:border-slate-700 dark:bg-slate-950"
                />
              </div>
              <div>
                <label htmlFor="card-label-input" className="mb-1 block text-sm font-medium">
                  Label (optional)
                </label>
                <input
                  id="card-label-input"
                  type="text"
                  value={cardLabel}
                  onChange={(e) => setCardLabel(e.target.value)}
                  placeholder="Primary Badge"
                  className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
                />
              </div>
              <div className="flex justify-end">
                <button
                  type="submit"
                  disabled={savingCard}
                  className="rounded-xl px-4 py-2 text-sm font-semibold text-white"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  {savingCard ? "Enrolling..." : `Enroll ${terms.card_singular}`}
                </button>
              </div>
            </form>
          </div>
        )}
      </ModalDialog>

      {/* Groups Manager Modal */}
      <ModalDialog
        open={groupsModalOpen}
        onClose={() => setGroupsModalOpen(false)}
        title={`Manage ${terms.group_plural}`}
      >
        <div className="space-y-4">
          <form onSubmit={handleCreateGroup} className="flex flex-col gap-2 sm:flex-row">
            <input
              type="text"
              required
              value={newGroupName}
              onChange={(e) => setNewGroupName(e.target.value)}
              placeholder={`New ${terms.group_singular.toLowerCase()} name`}
              className="flex-1 rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
            <input
              type="text"
              value={newGroupDesc}
              onChange={(e) => setNewGroupDesc(e.target.value)}
              placeholder="Description (optional)"
              className="flex-1 rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
            <button
              type="submit"
              className="rounded-xl px-4 py-2 text-sm font-semibold text-white"
              style={{ backgroundColor: "var(--accent)" }}
            >
              Add
            </button>
          </form>

          <ul className="divide-y divide-slate-200 rounded-xl border border-slate-200 dark:divide-slate-800 dark:border-slate-800">
            {groups.length === 0 ? (
              <li className="p-4 text-center text-sm text-slate-500">
                No {terms.group_plural.toLowerCase()} created yet.
              </li>
            ) : (
              groups.map((g) => (
                <li key={g.id} className="flex items-center justify-between px-3.5 py-2.5 text-sm">
                  <div>
                    <p className="font-medium">{g.name}</p>
                    <p className="text-xs text-slate-500">
                      {g.member_count} {terms.member_plural.toLowerCase()}
                      {g.description ? ` • ${g.description}` : ""}
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => void handleDeleteGroup(g.id)}
                    aria-label={`Delete ${g.name}`}
                    className="rounded-lg p-1.5 text-rose-600 hover:bg-rose-50 dark:text-rose-400 dark:hover:bg-rose-950/50"
                  >
                    <Trash2 className="h-4 w-4" />
                  </button>
                </li>
              ))
            )}
          </ul>
        </div>
      </ModalDialog>

      {/* CSV Import Modal */}
      <ModalDialog
        open={csvModalOpen}
        onClose={() => setCsvModalOpen(false)}
        title={`Bulk Import ${terms.member_plural} (CSV)`}
        maxWidthClass="max-w-xl"
      >
        <form onSubmit={handleImportCsv} className="space-y-4">
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Required column: <code>full_name</code>. Optional columns: <code>external_id</code>,{" "}
            <code>email</code>, <code>status</code>, <code>groups</code> (semicolon-separated),{" "}
            <code>card_uid</code>, plus any custom field keys.
          </p>

          <input
            type="file"
            accept=".csv,text/csv"
            onChange={(e) => void handleCsvFileSelect(e)}
            className="block w-full text-sm file:mr-3 file:rounded-lg file:border-0 file:bg-slate-100 file:px-3 file:py-1.5 file:text-xs file:font-semibold dark:file:bg-slate-800"
          />

          <textarea
            rows={7}
            required
            value={csvText}
            onChange={(e) => setCsvText(e.target.value)}
            placeholder="external_id,full_name,email,status,groups,card_uid&#10;1001,Jane Doe,jane@example.org,active,Staff,04:A1:B2:C3"
            className="w-full rounded-xl border border-slate-300 bg-white p-3 font-mono text-xs dark:border-slate-700 dark:bg-slate-950"
          />

          {csvResult && (
            <div className="rounded-xl border border-slate-200 bg-slate-50 p-3 text-xs dark:border-slate-700 dark:bg-slate-950">
              <p className="font-semibold">
                Created: {csvResult.created} • Updated: {csvResult.updated} • Cards enrolled:{" "}
                {csvResult.cards_enrolled}
              </p>
              {csvResult.errors.length > 0 && (
                <ul className="mt-2 list-disc space-y-0.5 pl-4 text-rose-600 dark:text-rose-400">
                  {csvResult.errors.map((err, idx) => (
                    <li key={idx}>
                      Row {err.row}: {err.message}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}

          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => setCsvModalOpen(false)}
              className="rounded-xl border border-slate-200 px-4 py-2 text-sm font-medium dark:border-slate-700"
            >
              Close
            </button>
            <button
              type="submit"
              disabled={importingCsv}
              className="rounded-xl px-4 py-2 text-sm font-semibold text-white"
              style={{ backgroundColor: "var(--accent)" }}
            >
              {importingCsv ? "Importing..." : "Run Import"}
            </button>
          </div>
        </form>
      </ModalDialog>
    </div>
  );
}
