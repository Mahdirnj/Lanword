import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AlertDialog, Button, Flex, Spinner } from "@radix-ui/themes";
import { strings } from "../strings";
import type { Settings } from "../types";

type Props = { language: Settings["language"] };
type Health = {
  addresses: string[]; peers: number; retrying: number; queued: number; transfers: number;
  recovered: number | null; error: string | null;
};
type Usage = { database: number; attachments: number; cache: number; received: number; freed: number; skipped: number };

export function NetworkHealth({ language }: Props) {
  const fa = language === "fa";
  const t = strings[language];
  const [data, setData] = useState<Health | null>();
  useEffect(() => {
    let closed = false;
    let timer: number;
    async function read() {
      const result = await invoke<Health>("network_health").catch(() => null);
      if (!closed) {
        setData(result);
        timer = window.setTimeout(read, 4000);
      }
    }
    void read();
    return () => { closed = true; clearTimeout(timer); };
  }, []);
  if (!data) return data === null ? <p role="alert">{t.failed}</p> : <Spinner />;
  const offline = data.error || !data.addresses.length;
  const status = data.error ? t.networkError : offline ? (fa ? "شبکهٔ محلی در دسترس نیست" : "No LAN interface")
    : data.retrying ? (fa ? "تلاش برای اتصال مجدد" : "Reconnecting")
    : data.peers ? (fa ? "شبکه فعال است" : "LAN active") : (fa ? "آماده، بدون کاربر دیگر" : "Ready · No peers");
  return <section className="p-3.5 [margin-block-end:18px] [border:1px_solid_var(--line)] rounded-[12px] bg-surface text-[13px]">
    <strong className="before:size-2 before:[content:''] before:inline-block before:me-2 before:rounded-[50%]
      before:[background:var(--green-9)] data-[health=retry]:before:[background:var(--amber-9)]
      data-[health=error]:before:[background:var(--red-9)]" role="status" data-health={offline ? "error" : data.retrying ? "retry" : "ready"}>{status}</strong>
    {data.error && <p className="inline-error" dir="auto">{data.error}</p>}
    <dl className="grid grid-cols-[1fr_minmax(0,auto)] [gap:7px_16px] my-3 [&_dt]:text-muted [&_dd]:m-0 [&_dd]:text-end
      [&_dd]:wrap-anywhere [&_dd]:tabular-nums">
      <dt>IPv4</dt><dd dir="ltr">{data.addresses.join(", ") || "—"}</dd>
      <dt>{t.peers}</dt><dd>{data.peers.toLocaleString(language)}</dd>
      <dt>{fa ? "اتصال‌های در حال تلاش مجدد" : "Peers retrying"}</dt><dd>{data.retrying.toLocaleString(language)}</dd>
      <dt>{fa ? "ارسال‌های در صف" : "Queued deliveries"}</dt><dd>{data.queued.toLocaleString(language)}</dd>
      <dt>{fa ? "انتقال‌های پذیرفته‌شده" : "Accepted transfers"}</dt><dd>{data.transfers.toLocaleString(language)}</dd>
      {data.recovered && <><dt>{fa ? "آخرین بازیابی شبکه" : "Last network reset"}</dt><dd>{new Date(data.recovered).toLocaleString(language)}</dd></>}
    </dl>
  </section>;
}

export function StorageUsage({ language }: Props) {
  const fa = language === "fa";
  const t = strings[language];
  const [usage, setUsage] = useState<Usage>();
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState(false);
  async function scan(clean: boolean) {
    setBusy(true);
    setError(false);
    try { setUsage(await invoke<Usage>("storage_usage", { clean })); }
    catch { setError(true); }
    finally { setBusy(false); }
  }
  useEffect(() => { void scan(false); }, []);
  function size(bytes: number) {
    const unit = bytes >= 1024 ** 3 ? 3 : bytes >= 1024 ** 2 ? 2 : bytes >= 1024 ? 1 : 0;
    return <bdi dir="ltr">{(bytes / 1024 ** unit).toLocaleString(language, { maximumFractionDigits: 1 })} {["B","KiB","MiB","GiB"][unit]}</bdi>;
  }
  const clean = fa ? "پاک‌سازی کش" : "Clear cache";
  return <section className="p-3.5 [margin-block-end:18px] [border:1px_solid_var(--line)] rounded-[12px] bg-surface text-[13px]" aria-busy={busy}>
    <strong>{fa ? "فضای محلی برنامه" : "Local app storage"}</strong>
    {usage && <>
      <b className="block text-[22px] text-accent-text [margin-block-start:6px]">{size(usage.database + usage.attachments + usage.cache)}</b>
      <dl className="grid grid-cols-[1fr_minmax(0,auto)] [gap:7px_16px] my-3 [&_dt]:text-muted [&_dd]:m-0 [&_dd]:text-end
        [&_dd]:wrap-anywhere [&_dd]:tabular-nums">
        <dt>{fa ? "پایگاه داده" : "Database"}</dt><dd>{size(usage.database)}</dd>
        <dt>{fa ? "پیوست‌های داخلی" : "Stored attachments"}</dt><dd>{size(usage.attachments)}</dd>
        <dt>{fa ? "کش فایل‌های بازشده" : "Opened file cache"}</dt><dd>{size(usage.cache)}</dd>
        <dt>{fa ? "دانلودهای ثبت‌شده (جدا از مجموع)" : "Recorded downloads (excluded)"}</dt><dd>{size(usage.received)}</dd>
      </dl>
    </>}
    <Flex gap="2" align="center">
      <AlertDialog.Root>
        <AlertDialog.Trigger><Button type="button" size="1" variant="soft" disabled={busy || !usage?.cache}>{clean}</Button></AlertDialog.Trigger>
        <AlertDialog.Content maxWidth="390px">
          <AlertDialog.Title>{clean}</AlertDialog.Title>
          <AlertDialog.Description>{fa ? "فقط کپی‌های یکسان با فایل اصلی پاک می‌شوند. دانلودها، فایل‌های ویرایش‌شده و پیام‌ها باقی می‌مانند." : "Only identical copies of existing attachments will be removed. Downloads, edited files and messages are kept."}</AlertDialog.Description>
          <Flex gap="2" justify="end" mt="4">
            <AlertDialog.Cancel><Button type="button" variant="soft" color="gray">{t.cancelSettings}</Button></AlertDialog.Cancel>
            <AlertDialog.Action><Button type="button" onClick={() => void scan(true)}>{clean}</Button></AlertDialog.Action>
          </Flex>
        </AlertDialog.Content>
      </AlertDialog.Root>
      <Button type="button" size="1" variant="ghost" disabled={busy} onClick={() => void scan(false)}>{fa ? "محاسبه دوباره" : "Recalculate"}</Button>
      {busy && <Spinner />}
    </Flex>
    {error && <p role="alert">{t.failed}</p>}
    {usage && (usage.freed > 0 || usage.skipped > 0) && <p role="status">{fa ? "آزاد شد" : "Freed"} {size(usage.freed)} · {fa ? "حفظ شد" : "Kept"} {usage.skipped.toLocaleString(language)}</p>}
  </section>;
}
