export type TrackSource = "local" | "ytmusic";

export interface Track {
  id: string;
  title: string;
  artist: string;
  duration_secs: number | null;
  source: TrackSource;
  uri: string;
  thumbnail: string | null;
}

export interface Playlist {
  id: string;
  name: string;
  tracks: Track[];
}

export type LoopMode = "none" | "all" | "one";

export interface PlayerStatus {
  current_track: Track | null;
  is_playing: boolean;
  volume: number;
  queue_index: number | null;
  queue_len: number;
  shuffle: boolean;
  loop_mode: LoopMode;
  position_secs: number;
  duration_secs: number;
}

export interface AppErrorPayload {
  kind: string;
  message: string;
}

export type ActiveTab = "search" | "local" | "playlist" | "queue" | "foryou" | "library" | "home";

export const state = {
  activeTab: "search" as ActiveTab,
  searchResults: [] as Track[],
  feedTracks: [] as Track[],
  libTracks: [] as Track[],
  homeTracks: [] as Track[],
  homeSections: [] as { title: string; tracks: Track[] }[],
  favIds: new Set<string>(),
  localTracks: [] as Track[],
  playlists: [] as Playlist[],
  selectedPlaylistId: null as string | null,
  queue: [] as Track[],
  player: null as PlayerStatus | null,
};
