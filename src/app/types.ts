export type Presence = "online" | "away" | "busy" | "offline";
export type Layout = "tabs" | "separate" | "main";
export const PUBLIC_CHAT = "public";

interface Personal {
  firstName: string;
  lastName: string;
  about: string;
}

export const soundEvents = ["incomingMessage", "publicMessage", "incomingFile", "transferComplete", "userOnline", "userOffline"] as const;
export type SoundEvent = typeof soundEvents[number];

export interface Settings {
  network: { udp: number; tcp: number; timeoutMs: number };
  statusAlerts: boolean;
  notifyWhenBusy: boolean;
  soundWhenBusy: boolean;
  sounds: { enabled: boolean; events: SoundEvent[]; custom: Partial<Record<SoundEvent, string>> };
  autoReceive: boolean;
  personal: Personal;
  hideTime: boolean;
  showDate: boolean;
  ctrlEnter: boolean;
  searchWithF: boolean;
  emojiWithPeriod: boolean;
  attachWithO: boolean;
  compactList: boolean;
  hidePreviews: boolean;
  reduceMotion: boolean;
  alwaysOnTop: boolean;
  calendar: string;
  wallpaper: string;
  accent: "indigo" | "teal" | "violet" | "blue";
  preserveSpaces: boolean;
  messageSize: "auto" | "small" | "normal" | "large" | number;
  name: string;
  avatar: number;
  photo: string | null;
  presence: Presence;
  language: "en" | "fa";
  theme: "system" | "light" | "dark";
  layout: Layout;
  autostart: boolean;
  startHidden: boolean;
  hideTray: boolean;
  minimizeToTray: boolean;
  doubleClickTray: boolean;
  disableNotifications: boolean;
  disableMessageBanners: boolean;
  trayToggle: boolean;
  privateNotifications: boolean;
  downloadDirectory: string | null;
}

export interface Contact {
  personal: Personal;
  id: string;
  name: string;
  username: string;
  avatar: number;
  photo: string | null;
}

export interface Conversation {
  contact: Contact;
  presence: Presence;
  unread: number;
  typing: boolean;
  last: string | null;
  lastFile: boolean;
  time: number | null;
  pinned: boolean;
  muted: boolean;
  available: boolean;
  sharedChats: boolean;
  managedRooms: boolean;
  roomMembers: number | null;
  roomManagement: { owner: boolean; revision: number; members: string[] } | null;
}

export interface Snapshot {
  username: string;
  settings: Settings;
  activeNetwork: Settings["network"];
  historyDirectory: string;
  defaultDownloadDirectory: string;
  conversations: Conversation[];
  networkError: string | null;
  localTest: boolean;
  publicUnread: number;
}

export interface Message {
  pinned?: boolean;
  edited?: number;
  deliveredAt?: number;
  seenAt?: number;
  reactions: { emoji: string; count: number; mine: boolean }[];
  peer: string;
  id: string;
  outgoing: boolean;
  text: string;
  time: number;
  delivery: "queued" | "delivered" | "read";
  file: { name: string; mime: string; size: number } | null;
  transfer: "offered" | "accepted" | "rejected" | "cancelled" | "complete" | null;
  progress: number;
  reply: string | null;
  author?: string;
}
