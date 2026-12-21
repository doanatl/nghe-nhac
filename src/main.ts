import { api } from "./api";
import { state, type ActiveTab, type AppErrorPayload, type Track } from "./state";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const statusBar = $("status-bar");
const errorToast = $("error-toast");
const playlistListEl = $("playlist-list");
const trackListEl = $("track-list");

let toastTimer: number | undefined;

function setStatus(msg: string) {
  statusBar.textContent = msg;
}

function showError(err: unknown) {
  const payload = err as Partial<AppErrorPayload>;
  const text = payload?.message
    ? `[${payload.kind ?? "ERROR"}] ${payload.message}`
    : String(err);

  errorToast.textContent = text;
  errorToast.classList.remove("hidden");
  setStatus("Có lỗi xảy ra");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => errorToast.classList.add("hidden"), 5000);
}

function thumbUrl(t: Track): string | null {
  if (t.source === "ytmusic") return `https://i.ytimg.com/vi/${t.id}/mqdefault.jpg`;
  return t.thumbnail;
}

function makeCover(t: Track | null, cls: string): HTMLElement {
  const url = t ? thumbUrl(t) : null;
  if (url) {
    const img = document.createElement("img");
    img.className = cls;
    img.src = url;
    img.loading = "lazy";
    img.alt = "";
    img.onerror = () => img.replaceWith(makeCover(null, cls));
    return img;
  }
  const ph = document.createElement("div");
  ph.className = `${cls} cover-ph`;
  ph.textContent = "♪";
  return ph;
}

function fmtTime(sec: number): string {
  const s = Math.max(0, Math.floor(sec || 0));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

let seeking = false;
function updateSeekUi(p: { position_secs: number; duration_secs: number }) {
  if (seeking) return;
  const slider = $<HTMLInputElement>("seek-slider");
  slider.max = String(Math.max(0, Math.floor(p.duration_secs)));
  slider.value = String(Math.floor(p.position_secs));
  $("time-cur").textContent = fmtTime(p.position_secs);
  $("time-dur").textContent = fmtTime(p.duration_secs);
}

function formatDuration(secs: number | null): string {
  if (!secs || secs <= 0) return "--:--";
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

function markPlaying() {
  const id = state.player?.current_track?.id;
  document.querySelectorAll<HTMLElement>(".track-row").forEach((r) => {
    r.classList.toggle("playing", !!id && r.dataset.id === id);
  });
}

function renderPlayer() {
  updateFavBtn();
  markPlaying();
  const p = state.player;
  const titleEl = $("np-title");
  const artistEl = $("np-artist");
  const playBtn = $("btn-play-pause");
  const shuffleBtn = $("btn-shuffle");
  const loopBtn = $("btn-loop");
  const volSlider = $<HTMLInputElement>("volume-slider");
  const volVal = $("volume-val");

  const coverHost = $("np-cover");
  coverHost.replaceChildren(makeCover(p?.current_track ?? null, "cover"));

  if (!p || !p.current_track) {
    titleEl.textContent = "Chưa phát bài nào";
    artistEl.textContent = "—";
    playBtn.textContent = "▶";
  } else {
    titleEl.textContent = p.current_track.title;
    artistEl.textContent = `${p.current_track.artist} · ${p.current_track.source === "ytmusic" ? "YT Music" : "Local"}`;
    playBtn.textContent = p.is_playing ? "⏸" : "▶";
  }

  if (p) {
    shuffleBtn.classList.toggle("active", p.shuffle);
    loopBtn.classList.toggle("active", p.loop_mode !== "none");
    loopBtn.textContent = p.loop_mode === "one" ? "↻1" : "↻";
    volSlider.value = String(p.volume);
    volVal.textContent = `${p.volume}%`;
  }
}

function renderPlaylists() {
  playlistListEl.innerHTML = "";
  if (state.playlists.length === 0) {
    const empty = document.createElement("li");
    empty.className = "empty";
    empty.style.padding = "12px 4px";
    empty.textContent = "Chưa có playlist nào";
    playlistListEl.appendChild(empty);
    return;
  }

  for (const pl of state.playlists) {
    const li = document.createElement("li");
    li.className = `list-item ${pl.id === state.selectedPlaylistId ? "active" : ""}`;

    const label = document.createElement("span");
    label.textContent = `${pl.name} (${pl.tracks.length})`;
    label.style.flex = "1";
    label.onclick = () => {
      state.selectedPlaylistId = pl.id;
      switchTab("playlist");
      renderPlaylists();
    };

    const delBtn = document.createElement("button");
    delBtn.className = "btn danger";
    delBtn.textContent = "✕";
    delBtn.title = "Xóa playlist";
    delBtn.onclick = async (e) => {
      e.stopPropagation();
      try {
        await api.deletePlaylist(pl.id);
        if (state.selectedPlaylistId === pl.id) state.selectedPlaylistId = null;
        await refreshPlaylists();
        renderTracks();
      } catch (err) {
        showError(err);
      }
    };

    li.append(label, delBtn);
    playlistListEl.appendChild(li);
  }
}

function getVisibleTracks(): Track[] {
  switch (state.activeTab) {
    case "search":
      return state.searchResults;
    case "local":
      return state.localTracks;
    case "queue":
      return state.queue;
    case "foryou":
      return state.feedTracks;
    case "library":
      return state.libTracks;
    case "home":
      return state.homeTracks;
    case "playlist": {
      const pl = state.playlists.find((p) => p.id === state.selectedPlaylistId);
      return pl ? pl.tracks : [];
    }
  }
}

function renderTracks() {
  const tracks = getVisibleTracks();
  trackListEl.innerHTML = "";

  if (tracks.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty";
    empty.textContent = "Danh sách trống.";
    trackListEl.appendChild(empty);
    return;
  }

  tracks.forEach((track, idx) => {
    const row = document.createElement("div");
    row.className = "track-row";

    const meta = document.createElement("div");
    meta.className = "track-meta";
    const title = document.createElement("div");
    title.className = "track-title";
    title.textContent = track.title;
    const sub = document.createElement("div");
    sub.className = "track-sub";
    sub.textContent = `${track.artist} · ${formatDuration(track.duration_secs)} · ${
      track.source === "ytmusic" ? "YT Music" : "Local"
    }`;
    meta.append(title, sub);

    const actions = document.createElement("div");
    actions.className = "track-actions";

    const playBtn = document.createElement("button");
    playBtn.className = "btn primary";
    playBtn.textContent = "Phát";
    playBtn.onclick = async () => {
      try {
        setStatus(`Đang nạp: ${track.title}...`);
        // Luôn nạp cả danh sách hiện thấy làm hàng đợi, bắt đầu từ bài được bấm
        state.player = await api.playTracksQueue(tracks, idx);
        state.queue = await api.getQueue();
        renderPlayer();
        setStatus(`Đang phát: ${track.title}`);
      } catch (err) {
        showError(err);
      }
    };
    actions.appendChild(playBtn);

    const favBtn = document.createElement("button");
    favBtn.className = "btn";
    favBtn.title = "Yêu thích";
    favBtn.textContent = state.favIds.has(track.id) ? "♥" : "♡";
    favBtn.onclick = async () => {
      try {
        favBtn.textContent = (await toggleFav(track)) ? "♥" : "♡";
      } catch (err) {
        showError(err);
      }
    };
    actions.appendChild(favBtn);

    if (state.activeTab !== "queue") {
      const qBtn = document.createElement("button");
      qBtn.className = "btn";
      qBtn.textContent = "+ Hàng đợi";
      qBtn.onclick = async () => {
        try {
          state.player = await api.addToQueue(track);
          state.queue = await api.getQueue();
          renderPlayer();
          setStatus(`Đã thêm vào hàng đợi: ${track.title}`);
        } catch (err) {
          showError(err);
        }
      };
      actions.appendChild(qBtn);
    }

    if (state.activeTab !== "playlist" && state.playlists.length > 0) {
      const plBtn = document.createElement("button");
      plBtn.className = "btn";
      plBtn.textContent = "+ Playlist";
      plBtn.onclick = async () => {
        const targetId = state.selectedPlaylistId ?? state.playlists[0].id;
        try {
          await api.addTrackToPlaylist(targetId, track);
          await refreshPlaylists();
          setStatus(`Đã lưu vào playlist`);
        } catch (err) {
          showError(err);
        }
      };
      actions.appendChild(plBtn);
    }

    if (state.activeTab === "playlist" && state.selectedPlaylistId) {
      const rmBtn = document.createElement("button");
      rmBtn.className = "btn danger";
      rmBtn.textContent = "Xóa";
      rmBtn.onclick = async () => {
        try {
          await api.removeTrackFromPlaylist(state.selectedPlaylistId!, track.id);
          await refreshPlaylists();
          renderTracks();
        } catch (err) {
          showError(err);
        }
      };
      actions.appendChild(rmBtn);
    }

    let hoverTimer: number | undefined;
    row.onmouseenter = () => {
      if (track.source !== "ytmusic") return;
      hoverTimer = window.setTimeout(() => api.prefetchTrack(track).catch(() => {}), 250);
    };
    row.onmouseleave = () => window.clearTimeout(hoverTimer);

    row.dataset.id = track.id;
    if (state.player?.current_track?.id === track.id) row.classList.add("playing");
    row.onclick = (e) => {
      if (!(e.target as HTMLElement).closest(".track-actions")) playBtn.click();
    };
    row.append(makeCover(track, "cover"), meta, actions);
    trackListEl.appendChild(row);
  });
}

async function loadFeed(kind: string) {
  const cur = state.player?.current_track;
  setStatus("Đang tải danh sách từ YouTube...");
  try {
    state.feedTracks = await api.getFeed(kind, cur?.source === "ytmusic" ? cur.id : undefined);
    renderTracks();
    setStatus(`Đã tải ${state.feedTracks.length} bài`);
  } catch (err) {
    showError(err);
  }
}

let libKind = "favorites";

function updateFavBtn() {
  const id = state.player?.current_track?.id;
  $("btn-fav").textContent = id && state.favIds.has(id) ? "♥" : "♡";
}

async function toggleFav(track: Track): Promise<boolean> {
  const on = await api.toggleFavorite(track);
  if (on) state.favIds.add(track.id);
  else state.favIds.delete(track.id);
  updateFavBtn();
  if (state.activeTab === "library" && libKind === "favorites") await loadLibrary("favorites");
  return on;
}

async function loadLibrary(kind: string) {
  libKind = kind;
  try {
    state.libTracks = await api.getLibrary(kind);
    renderTracks();
  } catch (err) {
    showError(err);
  }
}

async function loadHome() {
  setStatus("Đang tải trang chủ YouTube Music (thử nghiệm)...");
  try {
    state.homeSections = await api.getHome();
    const chips = $("home-chips");
    chips.replaceChildren();
    state.homeSections.forEach((sec, i) => {
      const b = document.createElement("button");
      b.className = "btn";
      b.textContent = sec.title;
      b.onclick = () => {
        state.homeTracks = sec.tracks;
        renderTracks();
      };
      chips.appendChild(b);
      if (i === 0) b.click();
    });
    setStatus(`Đã tải ${state.homeSections.length} mục gợi ý`);
  } catch (err) {
    showError(err);
  }
}

function switchTab(tab: ActiveTab) {
  state.activeTab = tab;
  $("foryou-panel").classList.toggle("hidden", tab !== "foryou");
  $("library-panel").classList.toggle("hidden", tab !== "library");
  $("home-panel").classList.toggle("hidden", tab !== "home");
  const titles: Record<string, string> = {
    home: "Trang chủ", search: "Kết quả tìm kiếm", library: "Thư viện", foryou: "Dành cho bạn",
    local: "Nhạc máy tính", playlist: "Playlist", queue: "Hàng đợi",
  };
  $("view-title").textContent = titles[tab] ?? "";
  document.querySelectorAll<HTMLButtonElement>(".tab").forEach((el) => {
    el.classList.toggle("active", el.dataset.tab === tab);
  });
  renderTracks();
}

async function refreshPlaylists() {
  state.playlists = await api.listPlaylists();
  renderPlaylists();
}

async function refreshStatus() {
  state.player = await api.getPlayerStatus();
  state.queue = await api.getQueue();
  renderPlayer();
}

function bindEvents() {
  // Tabs
  document.querySelectorAll<HTMLButtonElement>(".tab").forEach((btn) => {
    btn.onclick = () => switchTab(btn.dataset.tab as ActiveTab);
  });

  // Search YT Music
  const doSearch = async () => {
    const q = $<HTMLInputElement>("search-input").value.trim();
    if (!q) return;
    try {
      setStatus(`Đang tìm "${q}" trên YT Music...`);
      state.searchResults = await api.searchYtMusic(q, 15);
      switchTab("search");
      setStatus(`Tìm thấy ${state.searchResults.length} bài hát`);
    } catch (err) {
      showError(err);
    }
  };
  $("search-btn").onclick = doSearch;
  $("search-input").addEventListener("keydown", (e) => {
    if (e.key === "Enter") doSearch();
  });

  // Create playlist
  $("create-playlist-btn").onclick = async () => {
    const input = $<HTMLInputElement>("new-playlist-input");
    const name = input.value.trim();
    if (!name) return;
    try {
      const pl = await api.createPlaylist(name);
      input.value = "";
      state.selectedPlaylistId = pl.id;
      await refreshPlaylists();
      switchTab("playlist");
    } catch (err) {
      showError(err);
    }
  };

  // Scan local folder
  $("scan-local-btn").onclick = async () => {
    const folder = $<HTMLInputElement>("local-folder-input").value.trim();
    if (!folder) return;
    try {
      setStatus(`Đang quét thư mục ${folder}...`);
      state.localTracks = await api.scanLocalFolder(folder);
      switchTab("local");
      setStatus(`Đã tìm thấy ${state.localTracks.length} file nhạc offline`);
    } catch (err) {
      showError(err);
    }
  };

  // Player controls
  $("btn-play-pause").onclick = async () => {
    try {
      state.player = await api.togglePause();
      renderPlayer();
    } catch (err) {
      showError(err);
    }
  };

  $("btn-next").onclick = async () => {
    try {
      setStatus("Đang chuyển bài tiếp...");
      state.player = await api.nextTrack();
      renderPlayer();
      setStatus(state.player.current_track ? `Đang phát: ${state.player.current_track.title}` : "Hết hàng đợi");
    } catch (err) {
      showError(err);
    }
  };

  $("btn-prev").onclick = async () => {
    try {
      setStatus("Đang quay lại bài trước...");
      state.player = await api.prevTrack();
      renderPlayer();
      setStatus(state.player.current_track ? `Đang phát: ${state.player.current_track.title}` : "Sẵn sàng");
    } catch (err) {
      showError(err);
    }
  };

  $("btn-shuffle").onclick = async () => {
    try {
      state.player = await api.toggleShuffle();
      renderPlayer();
    } catch (err) {
      showError(err);
    }
  };

  $("btn-loop").onclick = async () => {
    try {
      state.player = await api.cycleLoopMode();
      renderPlayer();
    } catch (err) {
      showError(err);
    }
  };

  const volSlider = $<HTMLInputElement>("volume-slider");
  let volTimer: number | undefined;
  volSlider.addEventListener("input", () => {
    const val = Number(volSlider.value);
    $("volume-val").textContent = `${val}%`;
    window.clearTimeout(volTimer); // debounce: tránh dồn lệnh vào pipe mpv
    volTimer = window.setTimeout(async () => {
      try {
        state.player = await api.setVolume(val);
      } catch (err) {
        showError(err);
      }
    }, 120);
  });
}

async function init() {
  bindEvents();
  try {
    await refreshPlaylists();
    await refreshStatus();
  } catch (err) {
    showError(err);
  }
  document.querySelectorAll<HTMLButtonElement>("[data-feed]").forEach((b) => {
    b.onclick = () => loadFeed(b.dataset.feed!);
  });
  const ck = $<HTMLSelectElement>("cookie-kind");
  const cf = $<HTMLInputElement>("cookie-file");
  const ap = $<HTMLInputElement>("autoplay-toggle");
  try {
    const st = await api.getSettings();
    ck.value = st.cookie_kind;
    cf.value = st.cookie_value;
    ap.checked = st.autoplay;
  } catch (err) {
    showError(err);
  }
  $("save-settings-btn").onclick = async () => {
    try {
      await api.saveSettings({ cookie_kind: ck.value, cookie_value: cf.value, autoplay: ap.checked });
      setStatus("Đã lưu cài đặt");
    } catch (err) {
      showError(err);
    }
  };

  const currentSettings = () => ({ cookie_kind: ck.value, cookie_value: cf.value, autoplay: ap.checked });
  $("open-login-btn").onclick = async () => {
    try {
      await api.openLoginPage(ck.value === "firefox" ? "firefox" : "chrome");
      setStatus("Hãy đăng nhập trong trình duyệt, đóng hẳn trình duyệt rồi bấm Kiểm tra đăng nhập");
    } catch (err) {
      showError(err);
    }
  };
  $("check-login-btn").onclick = async () => {
    setStatus("Đang kiểm tra đăng nhập...");
    try {
      await api.saveSettings(currentSettings());
      setStatus(await api.checkLogin());
    } catch (err) {
      showError(err);
    }
  };

  document.querySelectorAll<HTMLButtonElement>("[data-lib]").forEach((b) => {
    b.onclick = () => loadLibrary(b.dataset.lib!);
  });
  $("home-load-btn").onclick = () => loadHome();
  $("btn-fav").onclick = async () => {
    const t = state.player?.current_track;
    if (!t) return;
    try {
      await toggleFav(t);
    } catch (err) {
      showError(err);
    }
  };
  try {
    state.favIds = new Set(await api.getFavoriteIds());
    updateFavBtn();
  } catch (err) {
    showError(err);
  }

  const seekSlider = $<HTMLInputElement>("seek-slider");
  seekSlider.addEventListener("pointerdown", () => (seeking = true));
  seekSlider.addEventListener("input", () => {
    $("time-cur").textContent = fmtTime(Number(seekSlider.value));
  });
  seekSlider.addEventListener("change", async () => {
    try {
      state.player = await api.seek(Number(seekSlider.value));
    } catch (err) {
      showError(err);
    } finally {
      seeking = false;
    }
  });

  // Đồng bộ UI khi backend tự chuyển bài lúc hết bài
  window.setInterval(async () => {
    try {
      const p = await api.getPlayerStatus();
      const o = state.player;
      updateSeekUi(p);
      if (
        !o ||
        o.current_track?.id !== p.current_track?.id ||
        o.is_playing !== p.is_playing ||
        o.queue_len !== p.queue_len
      ) {
        state.player = p;
        state.queue = await api.getQueue();
        renderPlayer();
        if (state.activeTab === "queue") renderTracks();
        if (p.current_track) setStatus(`Đang phát: ${p.current_track.title}`);
      }
    } catch {
      /* bỏ qua lỗi poll */
    }
  }, 1000);
}

init();
