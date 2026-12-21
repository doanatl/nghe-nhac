import { invoke } from "@tauri-apps/api/core";
import type { PlayerStatus, Playlist, Track } from "./state";

export const api = {
  searchYtMusic: (query: string, limit = 15) =>
    invoke<Track[]>("search_ytmusic", { query, limit }),

  scanLocalFolder: (folderPath: string) =>
    invoke<Track[]>("scan_local_folder", { folderPath }),

  playTrackNow: (track: Track) =>
    invoke<PlayerStatus>("play_track_now", { track }),

  playTracksQueue: (tracks: Track[], startIndex: number) =>
    invoke<PlayerStatus>("play_tracks_queue", { tracks, startIndex }),

  addToQueue: (track: Track) =>
    invoke<PlayerStatus>("add_to_queue", { track }),

  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) => invoke<AppSettings>("save_app_settings", { settings }),
  getFeed: (kind: string, seedId?: string) => invoke<Track[]>("get_feed", { kind, seedId }),

  openLoginPage: (browser: string) => invoke<void>("open_login_page", { browser }),
  checkLogin: () => invoke<string>("check_login"),

  getLibrary: (kind: string) => invoke<Track[]>("get_library", { kind }),
  toggleFavorite: (track: Track) => invoke<boolean>("toggle_favorite", { track }),
  getFavoriteIds: () => invoke<string[]>("get_favorite_ids"),
  getHome: () => invoke<{ title: string; tracks: Track[] }[]>("get_home"),

  seek: (positionSecs: number) => invoke<PlayerStatus>("seek", { positionSecs }),

  prefetchTrack: (track: Track) => invoke<void>("prefetch_track", { track }),

  getQueue: () => invoke<Track[]>("get_queue"),

  togglePause: () => invoke<PlayerStatus>("toggle_pause"),

  nextTrack: () => invoke<PlayerStatus>("next_track"),

  prevTrack: () => invoke<PlayerStatus>("prev_track"),

  setVolume: (volume: number) =>
    invoke<PlayerStatus>("set_volume", { volume }),

  toggleShuffle: () => invoke<PlayerStatus>("toggle_shuffle"),

  cycleLoopMode: () => invoke<PlayerStatus>("cycle_loop_mode"),

  getPlayerStatus: () => invoke<PlayerStatus>("get_player_status"),

  listPlaylists: () => invoke<Playlist[]>("list_playlists"),

  createPlaylist: (name: string) =>
    invoke<Playlist>("create_playlist", { name }),

  deletePlaylist: (playlistId: string) =>
    invoke<void>("delete_playlist", { playlistId }),

  addTrackToPlaylist: (playlistId: string, track: Track) =>
    invoke<void>("add_track_to_playlist", { playlistId, track }),

  removeTrackFromPlaylist: (playlistId: string, trackId: string) =>
    invoke<void>("remove_track_from_playlist", { playlistId, trackId }),
};

export interface AppSettings {
  cookie_kind: string;
  cookie_value: string;
  autoplay: boolean;
}
