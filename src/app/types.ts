export type Presence = "online" | "away" | "busy" | "offline";
export type Layout = "tabs" | "separate" | "main";
export const PUBLIC_CHAT = "public";

export interface Settings {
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
  trayToggle: boolean;
  privateNotifications: boolean;
  downloadDirectory: string | null;
}

export interface Contact {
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
  defaultDownloadDirectory: string;
  conversations: Conversation[];
  networkError: string | null;
  localTest: boolean;
  publicUnread: number;
}

export interface Message {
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
