<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { storeToRefs } from "pinia";
import { listen } from "@tauri-apps/api/event";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { useAccountsStore } from "@/stores/accounts";
import { useFoldersStore } from "@/stores/folders";
import { useMessagesStore } from "@/stores/messages";
import { useUiStore } from "@/stores/ui";
import { usePlatformStore } from "@/stores/platform";
import * as api from "@/lib/tauri";
import { openReaderWindow } from "@/lib/reader-window";
import { openComposeWindow } from "@/lib/compose-window";
import Toolbar from "@/components/mail/Toolbar.vue";
import FolderTree from "@/components/mail/FolderTree.vue";
import MessageList from "@/components/mail/MessageList.vue";
import MessageReader from "@/components/mail/MessageReader.vue";
import OutboxList from "@/components/mail/OutboxList.vue";
import { OUTBOX_FOLDER } from "@/lib/types";
import MobileAppBar from "@/components/mobile/MobileAppBar.vue";
import MobileIconButton from "@/components/mobile/MobileIconButton.vue";

const accountsStore = useAccountsStore();
const foldersStore = useFoldersStore();
const messagesStore = useMessagesStore();
const uiStore = useUiStore();
const platformStore = usePlatformStore();
const router = useRouter();

const { isMobile } = storeToRefs(platformStore);
const activeFolderName = computed(() => {
  if (foldersStore.activeFolderPath === OUTBOX_FOLDER) return "Outbox";
  return (
    foldersStore.folders.find((f) => f.path === foldersStore.activeFolderPath)
      ?.name ?? "Inbox"
  );
});
const isOutboxFolder = computed(
  () => foldersStore.activeFolderPath === OUTBOX_FOLDER,
);
// True when the folder currently being viewed is the account's Drafts
// folder. Clicking a message here resumes it in the composer instead of
// opening the read-only reader.
const isDraftsFolder = computed(
  () =>
    foldersStore.folders.find((f) => f.path === foldersStore.activeFolderPath)
      ?.folder_type === "drafts",
);

/// Resume a saved draft: open a compose window pointed at the draft's
/// message id. ComposeView fetches the draft body (decrypting it first
/// when it's an encrypted draft) and pre-fills the form. Shared by the
/// desktop and mobile open-message handlers.
function resumeDraft(messageId: string) {
  const accountId = accountsStore.activeAccountId;
  if (!accountId) return;
  openComposeWindow({ accountId, draftId: messageId });
}
const activeAccountEmail = computed(
  () => accountsStore.activeAccount()?.email ?? "",
);

function onMobileOpenMessage(messageId: string) {
  if (isDraftsFolder.value) {
    resumeDraft(messageId);
    return;
  }
  router.push(`/mail/thread/${encodeURIComponent(messageId)}`);
}

// Right mode: inline reader pane next to the message list
const showRightReader = computed(() =>
  uiStore.messageViewMode === "right" && uiStore.readerVisible,
);

// Bottom mode: reader pane stacked below the list (single message)
const showBottomReader = computed(() =>
  uiStore.messageViewMode === "bottom" && uiStore.readerVisible,
);

// Tab mode state: open message tabs. activeTabId === null means the
// pinned "Messages" list tab.
interface MessageTab {
  messageId: string;
  subject: string;
}
const messageTabs = ref<MessageTab[]>([]);
const activeTabId = ref<string | null>(null);

function activateMessageTab(messageId: string) {
  activeTabId.value = messageId;
  // Avoid re-fetching the body when MessageList has already loaded it
  // (single-click → loadMessage → double-click → activateMessageTab).
  if (messagesStore.activeMessageId !== messageId) {
    messagesStore.loadMessage(messageId);
  }
}

function activateListTab() {
  activeTabId.value = null;
}

function closeTab(messageId: string) {
  const idx = messageTabs.value.findIndex((t) => t.messageId === messageId);
  if (idx === -1) return;
  messageTabs.value.splice(idx, 1);
  if (activeTabId.value === messageId) {
    if (messageTabs.value.length > 0) {
      const next = messageTabs.value[Math.max(0, idx - 1)];
      activateMessageTab(next.messageId);
    } else {
      activeTabId.value = null;
    }
  }
}

// Guarded helper used by the reader's close event; activeTabId is non-null
// whenever the reader is visible, but vue-tsc can't narrow across template
// branches so we check explicitly.
function closeActiveTab() {
  if (activeTabId.value !== null) {
    closeTab(activeTabId.value);
  }
}

// Resizing state
const resizingPane = ref<"folder" | "list" | null>(null);
const startX = ref(0);
const startWidth = ref(0);

function startResize(pane: "folder" | "list", event: MouseEvent) {
  resizingPane.value = pane;
  startX.value = event.clientX;
  startWidth.value =
    pane === "folder"
      ? uiStore.folderPaneWidth
      : uiStore.messageListWidth;
  document.addEventListener("mousemove", onResize);
  document.addEventListener("mouseup", stopResize);
  document.body.style.cursor = "col-resize";
  document.body.style.userSelect = "none";
}

function onResize(event: MouseEvent) {
  const delta = event.clientX - startX.value;
  const newWidth = Math.max(120, Math.min(600, startWidth.value + delta));
  if (resizingPane.value === "folder") {
    uiStore.folderPaneWidth = newWidth;
  } else if (resizingPane.value === "list") {
    uiStore.messageListWidth = newWidth;
  }
}

function stopResize() {
  resizingPane.value = null;
  document.removeEventListener("mousemove", onResize);
  document.removeEventListener("mouseup", stopResize);
  document.body.style.cursor = "";
  document.body.style.userSelect = "";
}

const bottomDivider = ref<HTMLElement | null>(null);
const bottomPanesHeight = ref(0);
const dragPercent = ref<number | null>(null);
let grabOffset = 0;

watch(bottomDivider, (divider, _, onCleanup) => {
  if (!divider) return;
  const stack = divider.parentElement!;
  const observer = new ResizeObserver(() => {
    bottomPanesHeight.value = stack.clientHeight - divider.offsetHeight;
  });
  observer.observe(stack);
  onCleanup(() => {
    observer.disconnect();
    dragPercent.value = null;
  });
});

// Cap each minimum at a third of the space so short windows still allow resizing.
function minimumPanePercent(pixels: number) {
  const height = bottomPanesHeight.value;
  return height > 0 ? 100 * Math.min(pixels / height, 1 / 3) : 0;
}

const minReaderPercent = computed(() => minimumPanePercent(200));
const maxReaderPercent = computed(() => 100 - minimumPanePercent(150));

function clampReaderPercent(percent: number) {
  return Math.max(minReaderPercent.value, Math.min(maxReaderPercent.value, percent));
}

const readerPercent = computed(() =>
  clampReaderPercent(dragPercent.value ?? uiStore.bottomReaderPercent),
);

function startBottomResize(event: PointerEvent) {
  if (!event.isPrimary || event.button !== 0) return;
  const divider = bottomDivider.value!;
  grabOffset = divider.getBoundingClientRect().bottom - event.clientY;
  divider.setPointerCapture(event.pointerId);
}

function resizeBottom(event: PointerEvent) {
  const divider = bottomDivider.value!;
  if (!event.isPrimary || !divider.hasPointerCapture(event.pointerId)) return;
  const stack = divider.parentElement!.getBoundingClientRect();
  const height = stack.height - divider.getBoundingClientRect().height;
  if (height > 0) {
    dragPercent.value = 100 * (stack.bottom - event.clientY - grabOffset) / height;
  }
}

function finishBottomResize() {
  if (dragPercent.value !== null) uiStore.setBottomReaderPercent(readerPercent.value);
  dragPercent.value = null;
}

function adjustBottomReader(delta: number) {
  uiStore.setBottomReaderPercent(clampReaderPercent(readerPercent.value + delta));
}

// Double-click behavior depends on view mode:
//  - right, bottom: ensure the inline reader pane is visible
//  - none:          open the message in a new standalone window
//  - tab:           open the message in a new tab (or focus existing)
function onOpenMessage(messageId: string) {
  // Drafts resume into the composer regardless of the reader view mode.
  if (isDraftsFolder.value) {
    resumeDraft(messageId);
    return;
  }
  if (
    uiStore.messageViewMode === "right" ||
    uiStore.messageViewMode === "bottom"
  ) {
    uiStore.showReader();
    return;
  }
  if (uiStore.messageViewMode === "none") {
    const accountId = accountsStore.activeAccountId;
    if (!accountId) return;
    const subject = messagesStore.subjectForMessage(messageId) ?? undefined;
    openReaderWindow(accountId, messageId, subject);
    return;
  }
  // Tab mode
  const existing = messageTabs.value.find((t) => t.messageId === messageId);
  if (!existing) {
    messageTabs.value.push({
      messageId,
      subject: messagesStore.subjectForMessage(messageId) ?? "(no subject)",
    });
  }
  activateMessageTab(messageId);
}

// Background prefetch after sync
async function startBackgroundPrefetch() {
  // Skip calendar-/contacts-only accounts (mail_protocol === "" via #43).
  for (const account of accountsStore.mailAccounts) {
    if (!account.enabled) continue;
    try {
      let fetched = 1;
      while (fetched > 0) {
        fetched = await api.prefetchBodies(account.id);
      }
    } catch (e) {
      console.error("Background prefetch error:", e);
    }
  }
}

// Desktop notifications for new mail
let notificationsAllowed = false;

async function initNotifications() {
  let granted = await isPermissionGranted();
  if (!granted) {
    const permission = await requestPermission();
    granted = permission === "granted";
  }
  notificationsAllowed = granted;
}

function notifyNewMail(accountId: string, count: number) {
  if (!notificationsAllowed || count === 0) return;
  // Don't notify if the window is focused — the user is already looking at it
  if (document.hasFocus()) return;

  const account = accountsStore.accounts.find(a => a.id === accountId);
  const accountName = account?.display_name || account?.email || "Account";
  const body = count === 1
    ? `1 new message in ${accountName}`
    : `${count} new messages in ${accountName}`;

  sendNotification({ title: "Chithi", body });
}

// Periodic sync every 2 minutes
let syncIntervalId: ReturnType<typeof setInterval> | null = null;

async function periodicSync() {
  // Skip calendar-/contacts-only accounts (mail_protocol === "" via #43).
  // Accounts sync concurrently — the backend serializes per account via
  // its sync guard, but one slow account (a large JMAP delta round, an
  // O365 Graph cycle) must not delay the others' start. The active folder
  // is a priority hint that only makes sense for the account it belongs to.
  const enabled = accountsStore.mailAccounts.filter((a) => a.enabled);
  await Promise.allSettled(
    enabled.map(async (account) => {
      try {
        await api.triggerSync(
          account.id,
          accountsStore.activeAccountId === account.id
            ? (foldersStore.activeFolderPath ?? undefined)
            : undefined,
        );
      } catch (e) {
        console.error("Periodic sync error:", e);
      }
    }),
  );
}

onMounted(async () => {
  await accountsStore.fetchAccounts();
  if (accountsStore.activeAccountId) {
    // fetchFolders() sets activeFolderPath; the messages store's watch on
    // [activeAccountId, activeFolderPath] then loads the inbox. No explicit
    // fetchMessages() here — that would double-fetch on cold start.
    await foldersStore.fetchFolders();
  }

  initNotifications();

  await listen("sync-complete", async (event) => {
    const payload = event.payload as { account_id: string; total_synced: number };
    console.log("sync-complete:", payload);
    notifyNewMail(payload.account_id, payload.total_synced);
    // Always refresh folders to update counts
    await foldersStore.fetchFolders();
    // Refresh message list if viewing the synced account
    if (
      accountsStore.activeAccountId === payload.account_id &&
      foldersStore.activeFolderPath
    ) {
      await messagesStore.fetchMessages();
    }
    startBackgroundPrefetch();
    // Calendar sync is now independent — runs on its own interval in calendar.ts
  });

  let lastRefresh = 0;
  await listen("sync-progress", async (event) => {
    const now = Date.now();
    const payload = event.payload as {
      account_id: string;
      synced: number;
      folder: string;
    };
    // Refresh when new messages synced in the folder we're viewing
    if (
      payload.synced > 0 &&
      now - lastRefresh > 2000 &&
      accountsStore.activeAccountId === payload.account_id
    ) {
      lastRefresh = now;
      await foldersStore.fetchFolders();
      if (foldersStore.activeFolderPath) {
        await messagesStore.fetchMessages();
      }
    }
  });

  // Start periodic sync every 2 minutes
  syncIntervalId = setInterval(periodicSync, 2 * 60 * 1000);

  // Start IMAP IDLE for push notifications
  api.startIdle().catch((e) => console.error("Failed to start IDLE:", e));

  // Listen for IDLE events
  await listen("idle-new-mail", async (event) => {
    const accountId = event.payload as string;
    console.log("IDLE new mail for account", accountId);
    try {
      await api.triggerSync(accountId, foldersStore.activeFolderPath ?? undefined);
    } catch (e) {
      console.error("IDLE sync trigger failed:", e);
    }
  });

  await listen("idle-disconnected", (event) => {
    console.warn("IDLE disconnected for account", event.payload);
  });

  await listen("idle-reconnected", (event) => {
    console.log("IDLE reconnected for account", event.payload);
  });
});

onUnmounted(() => {
  if (syncIntervalId) clearInterval(syncIntervalId);
  api.stopIdle().catch(() => {});
});
</script>

<template>
  <div v-if="isMobile" class="mail-view mobile">
    <MobileAppBar
      large
      :title="activeFolderName"
      :subtitle="activeAccountEmail"
    >
      <template #leading>
        <MobileIconButton
          aria-label="Open folders"
          @click="uiStore.openDrawer()"
        >
          <svg
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <line x1="4" y1="7" x2="20" y2="7" />
            <line x1="4" y1="12" x2="20" y2="12" />
            <line x1="4" y1="17" x2="20" y2="17" />
          </svg>
        </MobileIconButton>
      </template>
    </MobileAppBar>
    <div class="mobile-message-list">
      <MessageList mode="mobile" @open-message="onMobileOpenMessage" />
    </div>
    <button
      class="compose-fab"
      aria-label="Compose new message"
      @click="uiStore.openCompose()"
    >
      <svg
        viewBox="0 0 24 24"
        width="22"
        height="22"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      >
        <path d="M12 20h9" />
        <path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z" />
      </svg>
    </button>
  </div>

  <div v-else class="mail-view">
    <div class="mail-panes">
      <!-- Folder pane -->
      <div class="folder-pane" :style="{ width: uiStore.folderPaneWidth + 'px' }">
        <FolderTree />
      </div>
      <div class="resize-handle" @mousedown="startResize('folder', $event)"></div>

      <!-- Main pane (#150). Toolbar with Compose lives here so the
           "Compose" button sits above the message list, mirroring how
           Calendar's "+ Event" sits above the calendar grid. The
           "MAILBOXES" header inside the folder tree is the visual
           partner on the left. -->
      <div class="mail-main">
        <Toolbar />
        <div class="mail-content">

      <!-- Outbox view replaces the message list when the synthetic
           Outbox folder is selected. The pane-mode templates below
           are mutually exclusive with this. -->
      <OutboxList v-if="isOutboxFolder" data-testid="outbox-pane" />

      <!-- Right mode: message list + reader side by side -->
      <template v-if="!isOutboxFolder && uiStore.messageViewMode === 'right'">
        <div
          class="message-list-pane"
          :style="{ width: showRightReader ? uiStore.messageListWidth + 'px' : undefined }"
          :class="{ expanded: !showRightReader }"
        >
          <MessageList @open-message="onOpenMessage" />
        </div>
        <div
          v-if="showRightReader"
          class="resize-handle"
          @mousedown="startResize('list', $event)"
        ></div>
        <div v-if="showRightReader" class="reader-pane">
          <MessageReader @close="uiStore.hideReader()" />
        </div>
      </template>

      <!-- Bottom mode: message list on top, single-message reader below -->
      <template v-else-if="!isOutboxFolder && uiStore.messageViewMode === 'bottom'">
        <div class="stacked-content" data-testid="bottom-mode-content">
          <div
            class="message-list-pane expanded"
            :style="{ flexGrow: showBottomReader ? 100 - readerPercent : 1 }"
          >
            <MessageList @open-message="onOpenMessage" />
          </div>
          <template v-if="showBottomReader">
            <div
              ref="bottomDivider"
              class="bottom-divider"
              role="separator"
              tabindex="0"
              aria-label="Message pane"
              aria-orientation="horizontal"
              aria-controls="bottom-reader"
              :aria-valuemin="Math.round(minReaderPercent)"
              :aria-valuemax="Math.round(maxReaderPercent)"
              :aria-valuenow="Math.round(readerPercent)"
              title="Drag to resize the message pane. Double-click to reset."
              @pointerdown="startBottomResize"
              @pointermove="resizeBottom"
              @pointerup="finishBottomResize"
              @lostpointercapture="dragPercent = null"
              @keydown.up.prevent.stop="adjustBottomReader(5)"
              @keydown.down.prevent.stop="adjustBottomReader(-5)"
              @dblclick="uiStore.setBottomReaderPercent(50)"
            ></div>
            <div
              id="bottom-reader"
              class="bottom-reader-pane"
              data-testid="bottom-reader-pane"
              :style="{ flexGrow: readerPercent }"
            >
              <MessageReader @close="uiStore.hideReader()" />
            </div>
          </template>
        </div>
      </template>

      <!-- None mode: list only, no reader. Double-click opens a window. -->
      <template v-else-if="!isOutboxFolder && uiStore.messageViewMode === 'none'">
        <MessageList data-testid="none-mode-list" @open-message="onOpenMessage" />
      </template>

      <!-- Tab mode: tab bar on top, list or reader content below -->
      <template v-else-if="!isOutboxFolder">
        <div class="stacked-content" data-testid="tab-mode-content">
          <div class="tab-bar" role="tablist" data-testid="tab-bar">
            <div
              class="tab list-tab"
              :class="{ active: activeTabId === null }"
              data-testid="tab-messages"
            >
              <button
                type="button"
                class="tab-activate"
                role="tab"
                :aria-selected="activeTabId === null"
                @click="activateListTab"
                data-testid="tab-messages-btn"
              >
                <span class="tab-label">Messages</span>
              </button>
            </div>
            <div
              v-for="tab in messageTabs"
              :key="tab.messageId"
              class="tab message-tab"
              :class="{ active: activeTabId === tab.messageId }"
              :data-testid="`tab-message-${tab.messageId}`"
            >
              <button
                type="button"
                class="tab-activate"
                role="tab"
                :aria-selected="activeTabId === tab.messageId"
                @click="activateMessageTab(tab.messageId)"
                :data-testid="`tab-activate-${tab.messageId}`"
              >
                <span class="tab-label">{{ tab.subject }}</span>
              </button>
              <button
                type="button"
                class="tab-close"
                :aria-label="`Close tab: ${tab.subject}`"
                @click="closeTab(tab.messageId)"
                :data-testid="`tab-close-${tab.messageId}`"
              >
                &times;
              </button>
            </div>
          </div>
          <div class="tab-content-pane" data-testid="tab-content-pane">
            <MessageList v-if="activeTabId === null" @open-message="onOpenMessage" />
            <MessageReader v-else @close="closeActiveTab" />
          </div>
        </div>
      </template>
        </div><!-- /.mail-content -->
      </div><!-- /.mail-main -->
    </div>
  </div>
</template>

<style scoped>
.mail-view {
  display: flex;
  flex-direction: column;
  height: 100%;
  width: 100%;
}

.mail-panes {
  display: flex;
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}

/* Right side of the folder pane. Stacks the toolbar (with Compose)
   on top of the message-list / reader content. (#150) */
.mail-main {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
}
.mail-content {
  flex: 1;
  display: flex;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}

.folder-pane {
  flex-shrink: 0;
  min-width: 120px;
}

.message-list-pane {
  /* The configured width is preferred, not absolute. On narrow desktop
     windows the list yields space to the reader until it reaches its
     minimum, then returns to the configured width when space is available. */
  flex-shrink: 1;
  min-width: 200px;
}

.message-list-pane.expanded {
  flex: 1;
  width: auto !important;
}

.reader-pane {
  flex: 1;
  min-width: 200px;
}

.resize-handle {
  width: 4px;
  cursor: col-resize;
  background: transparent;
  flex-shrink: 0;
  transition: background 0.15s;
}

.resize-handle:hover {
  background: var(--color-accent);
}

.stacked-content {
  display: flex;
  flex-direction: column;
  flex: 1;
  width: 100%;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}

.stacked-content .message-list-pane {
  flex: 1;
  width: 100% !important;
  min-width: 0;
  min-height: 0;
  box-sizing: border-box;
}

.tab-content-pane {
  flex: 1;
  width: 100%;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
  display: flex;
}

.tab-content-pane > * {
  flex: 1;
  width: 100%;
  min-width: 0;
  min-height: 0;
  box-sizing: border-box;
  overflow: auto;
}

.tab-bar {
  display: flex;
  align-items: center;
  background: var(--color-bg-secondary);
  border-bottom: 1px solid var(--color-border);
  padding: 2px 4px;
  height: 36px;
  flex-shrink: 0;
  overflow-x: auto;
  gap: 2px;
}

.tab {
  display: flex;
  align-items: center;
  height: 28px;
  background: transparent;
  border-radius: 4px;
  min-width: 120px;
  max-width: 240px;
}

.tab.list-tab {
  min-width: 100px;
  max-width: 160px;
}

.tab:hover:not(.active) {
  background: var(--color-bg-hover);
}

.tab.active {
  background: var(--color-reader-bg);
}

.tab-activate {
  flex: 1;
  min-width: 0;
  padding: 0 10px;
  font-family: var(--font-sans);
  font-weight: 500;
  font-size: 12px;
  color: var(--color-text-muted);
  background: transparent;
  border: none;
  cursor: pointer;
  text-align: left;
  display: flex;
  align-items: center;
  height: 100%;
}

.tab.active .tab-activate,
.tab:hover .tab-activate {
  color: var(--color-text);
}

.tab-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: 1;
  min-width: 0;
}

.tab-close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  margin-right: 6px;
  font-size: 14px;
  line-height: 1;
  border: none;
  border-radius: 2px;
  background: transparent;
  color: var(--color-text-muted);
  opacity: 0;
  flex-shrink: 0;
  cursor: pointer;
  transition: opacity 0.1s, background 0.1s;
}

.tab:hover .tab-close,
.tab.active .tab-close {
  opacity: 1;
}

.tab-close:hover {
  background: var(--color-bg-tertiary);
  color: var(--color-text);
}

.bottom-divider {
  flex: 0 0 8px;
  display: grid;
  place-items: center;
  cursor: row-resize;
  touch-action: none;
  user-select: none;
  color: var(--color-text-muted);
  background: var(--color-bg-secondary);
  border-block: 1px solid var(--color-border);
}

.bottom-divider::after {
  content: "";
  width: 32px;
  height: 2px;
  border-radius: 1px;
  background: currentColor;
}

.bottom-divider:is(:hover, :active, :focus-visible) {
  color: var(--color-accent);
  border-color: currentColor;
}

.bottom-reader-pane {
  flex: 1;
  width: 100%;
  min-width: 0;
  min-height: 0;
  box-sizing: border-box;
  overflow: auto;
}

/* === Mobile layout === */
.mail-view.mobile {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  background: var(--color-bg);
}

.mail-view.mobile .mobile-message-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  background: var(--color-email-body-bg);
}

.compose-fab {
  position: fixed;
  right: 16px;
  bottom: calc(var(--mobile-tab-bar-h) + 16px + env(safe-area-inset-bottom));
  width: 56px;
  height: 56px;
  border-radius: 28px;
  border: 0;
  background: var(--color-accent);
  color: #fff;
  box-shadow: var(--shadow-fab);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 30;
  cursor: pointer;
}

:global([data-platform="android"]) .compose-fab {
  border-radius: 16px;
  bottom: calc(
    var(--mobile-tab-bar-h-android) + 16px + env(safe-area-inset-bottom)
  );
}
</style>
