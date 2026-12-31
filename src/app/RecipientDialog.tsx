import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button, Checkbox, Dialog, TextArea, TextField } from "@radix-ui/themes";
import type { Strings } from "./strings";
import type { Conversation } from "./types";
import { ProfileAvatar } from "./ui";

export function RecipientDialog({ mode, people, language, t, onClose, onDone, room }: {
  mode: "broadcast" | "room" | "edit";
  people: Pick<Conversation, "contact" | "presence">[];
  language: string;
  t: Strings;
  onClose: () => void;
  onDone: (room?: string) => void;
  room?: { id: string; name: string; revision: number; members: string[] };
}) {
  const broadcast = mode === "broadcast";
  const [everyone, setEveryone] = useState(broadcast);
  const [selection, setSelected] = useState(room?.members ?? []);
  const [text, setText] = useState("");
  const [name, setName] = useState(room?.name ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const roster = [...people, ...(room?.members ?? []).filter(id => !people.some(person => person.contact.id === id))
    .map(id => ({ contact: { id, name: t.unknownMember, username: "", avatar: 0, photo: null }, presence: "offline" as const }))];
  const availableSelection = selection.filter(id => roster.some(item => item.contact.id === id));
  const changed = !everyone && availableSelection.length !== selection.length;
  const count = everyone ? people.length : availableSelection.length;
  const tooLong = broadcast && new TextEncoder().encode(text.trim()).length > 16000;
  const tooMany = !broadcast && count > 255;
  const title = broadcast ? t.broadcast : room ? t.editRoom : t.createRoom;
  const canSubmit = (Boolean(room) || count > 0) && !changed && !tooLong && !tooMany && (!broadcast || Boolean(text.trim()));

  async function submit() {
    if (!canSubmit || busy) return;
    setBusy(true);
    setError("");
    try {
      if (broadcast) {
        await invoke("broadcast_message", { text, recipients: everyone ? null : availableSelection });
        onDone();
      } else if (room) {
        await invoke("edit_room", { peer: room.id, revision: room.revision, name, recipients: availableSelection });
        onDone();
      } else {
        const room = await invoke<string>("create_room", { name, recipients: availableSelection });
        onDone(room);
      }
    } catch (reason) {
      const message = String(reason);
      setError(message === "room members changed" ? t.roomChanged : message.includes("unavailable") ? t.recipientsChanged :
        message === "no available recipients" ? t.noAvailable : t.failed);
    } finally { setBusy(false); }
  }

  return <Dialog.Root open onOpenChange={open => { if (!open && !busy) onClose(); }}>
    <Dialog.Content className="recipient-dialog" maxWidth="420px">
      <Dialog.Title>{title}</Dialog.Title>
      <Dialog.Description size="2">{broadcast ? t.broadcastHint : room ? t.editRoomHint : t.roomHint}</Dialog.Description>
      <form className="grid gap-3 mbs-4 [&_.inline-error]:m-0 [&_.inline-error]:text-start" onSubmit={event => { event.preventDefault(); void submit(); }}>
        {broadcast
          ? <TextArea aria-label={t.compose} placeholder={t.compose} dir="auto" rows={3}
              value={text} readOnly={busy} onChange={event => setText(event.target.value)} />
          : <label className="grid gap-1.5 font-medium">{t.roomName}
              <TextField.Root value={name} dir="auto" maxLength={60}
                readOnly={busy} onChange={event => setName(event.target.value)} />
            </label>}
        <div className="recipient-heading flex items-center gap-2 justify-between flex-wrap">
          {broadcast ? <label className="flex items-center gap-2">
            <Checkbox checked={everyone} disabled={busy || !people.length}
              onCheckedChange={checked => setEveryone(checked === true)} />{t.allAvailable}
          </label> : <strong>{t.selectPeople}</strong>}
          <small aria-live="polite">{count.toLocaleString(language)} {t.selected}</small>
        </div>
        {!roster.length ? <p className="m-0 text-muted text-[13px] p-2.5 rounded-lg bg-subtle">{t.noAvailable}</p> :
          <div className="max-h-[min(185px,29vh)] overflow-y-auto [border:1px_solid_var(--line)] rounded-[10px]" role="group" aria-label={t.selectPeople}>
            {roster.map(({ contact, presence }) => <label key={contact.id} className="[&+&]:[border-block-start:1px_solid_var(--line)] has-data-disabled:cursor-default
              [&_.avatar-wrap]:[--diameter:29px] [&_.avatar-presence]:size-2.5 flex items-center gap-2 px-2.5 py-1.75
              cursor-pointer hover:bg-subtle focus-within:bg-subtle has-[[data-state=checked]]:bg-soft">
              <Checkbox checked={everyone || selection.includes(contact.id)} disabled={everyone || busy}
                onCheckedChange={checked => setSelected(current => checked
                  ? [...current, contact.id] : current.filter(id => id !== contact.id))} />
              <ProfileAvatar person={contact} presence={presence} />
              <span className="flex-1 grid min-w-0 gap-0">
                <strong className="truncate min-w-0 text-[13px] font-semibold"><bdi>{contact.name}</bdi></strong>
                {contact.username && <small className="truncate min-w-0 text-muted text-[12px]"><bdi>{contact.username}</bdi></small>}
              </span>
            </label>)}
          </div>}
        {changed && <div className="m-0 text-muted text-[13px] grid justify-items-start gap-1.25" role="status">
          {t.recipientsChanged}
          <Button type="button" size="1" variant="soft" disabled={busy} onClick={() => {
            setSelected(availableSelection);
            setError("");
          }}>{t.updateSelection}</Button>
        </div>}
        {(error || tooLong || tooMany) && <p className="inline-error" role="alert">
          {error || (tooLong ? t.longMessage : t.memberLimit)}
        </p>}
        <div className="flex items-center gap-2 [justify-content:end]">
          <Button type="button" color="gray" variant="soft" disabled={busy} onClick={onClose}>{t.close}</Button>
          <Button type="submit" className="primary" loading={busy} disabled={!canSubmit || busy}>
            {broadcast ? t.send : room ? t.save : t.create}
          </Button>
        </div>
      </form>
    </Dialog.Content>
  </Dialog.Root>;
}
