<script setup lang="ts">
import { ref, computed, onBeforeUnmount, onMounted } from "vue";
import { useCalendarStore } from "@/stores/calendar";
import { useAccountsStore } from "@/stores/accounts";
import type { Calendar } from "@/lib/types";
import { dragCalendarEvent, isCalendarDragging, canDragCalendarEvent } from "@/lib/calendar-drag-state";
import { showToast } from "@/lib/toast";
import * as api from "@/lib/tauri";

const emit = defineEmits<{
  calendarDrop: [payload: {
    eventId: string;
    targetCalendarId: string;
    targetAccountId: string;
    attendeesJson: string | null;
    organizerEmail: string | null;
  }];
}>();

const calendarStore = useCalendarStore();
const accountsStore = useAccountsStore();

function getAccountLabel(accountId: string): string {
  const account = accountsStore.accounts.find(
    (candidate) => candidate.id === accountId,
  );
  return account?.email ?? "";
}

const contextMenu = ref<{ x: number; y: number; calendarId: string; accountId: string } | null>(null);
const syncing = ref<string | null>(null);

function getCalendarColor(color: string): string {
  return color || "#4285f4";
}

// Suppress WebKit's synthetic click after a right-button release.
let menuOpenedAt = 0;

function onContextMenu(event: MouseEvent, calId: string, accountId: string) {
  event.preventDefault();
  event.stopPropagation();
  menuOpenedAt = performance.now();
  contextMenu.value = { x: event.clientX, y: event.clientY, calendarId: calId, accountId };
}

// A div avoids WebKitGTK labels toggling checkboxes on right-click.
function onLabelClick(event: MouseEvent, calId: string) {
  if (event.button !== 0) return;
  const target = event.target as HTMLElement | null;
  if (target?.tagName === "INPUT") return;
  calendarStore.toggleCalendarVisibility(calId);
}

function closeContextMenu() {
  contextMenu.value = null;
}

// A permanent listener avoids racing the teleported menu mount.
function onDocClickForMenu(event: MouseEvent) {
  if (!contextMenu.value) return;
  if (event.button !== 0) return;
  if (performance.now() - menuOpenedAt < 250) return;
  const target = event.target as HTMLElement | null;
  if (target?.closest(".cal-context-menu")) return;
  closeContextMenu();
}

onMounted(() => {
  document.addEventListener("click", onDocClickForMenu);
});
onBeforeUnmount(() => {
  document.removeEventListener("click", onDocClickForMenu);
});

const dropTargetCalendarId = ref<string | null>(null);
const canDrop = computed(() => isCalendarDragging.value &&
  canDragCalendarEvent(dragCalendarEvent.value,
    calendarStore.getDisplayedEvent(dragCalendarEvent.value?.id ?? "")));

function onCalendarItemEnter(calId: string) {
  if (!canDrop.value || !dragCalendarEvent.value) return;
  if (dragCalendarEvent.value.calendar_id === calId) return;
  dropTargetCalendarId.value = calId;
}

function onCalendarItemLeave(calId: string) {
  if (dropTargetCalendarId.value === calId) {
    dropTargetCalendarId.value = null;
  }
}

function onCalendarItemDrop(cal: Calendar) {
  if (!canDrop.value || !dragCalendarEvent.value) return;
  const event = dragCalendarEvent.value;
  if (event.calendar_id === cal.id) {
    dropTargetCalendarId.value = null;
    return;
  }
  dropTargetCalendarId.value = null;
  emit("calendarDrop", {
    eventId: event.id,
    targetCalendarId: cal.id,
    targetAccountId: cal.account_id,
    attendeesJson: event.attendees_json,
    organizerEmail: event.organizer_email,
  });
}

async function syncThisCalendar() {
  if (!contextMenu.value) return;
  const accountId = contextMenu.value.accountId;
  syncing.value = contextMenu.value.calendarId;
  closeContextMenu();

  try {
    await api.syncCalendars(accountId);
    await calendarStore.fetchCalendars();
    await calendarStore.fetchEvents();
  } catch (error) {
    console.error("Calendar sync failed:", error);
  } finally {
    syncing.value = null;
  }
}

const renaming = ref<{ calendar: Calendar; value: string } | null>(null);
const renameSaving = ref(false);
const renameError = ref<string | null>(null);

const recoloring = ref<{ calendar: Calendar; value: string } | null>(null);
const recolorSaving = ref(false);
const recolorError = ref<string | null>(null);

// Keep the palette aligned with backend-generated calendar colors.
const PALETTE: { hex: string; name: string }[] = [
  { hex: "#4285f4", name: "Blue" },
  { hex: "#0b8043", name: "Green" },
  { hex: "#8e24aa", name: "Purple" },
  { hex: "#d50000", name: "Red" },
  { hex: "#f4511e", name: "Orange" },
  { hex: "#039be5", name: "Cyan" },
  { hex: "#616161", name: "Grey" },
  { hex: "#e67c73", name: "Salmon" },
  { hex: "#f6bf26", name: "Yellow" },
  { hex: "#33b679", name: "Teal" },
];

function startRecolor() {
  if (!contextMenu.value) return;
  const cal = calendarStore.calendars.find(
    (c) => c.id === contextMenu.value!.calendarId,
  );
  closeContextMenu();
  if (!cal) return;
  recolorError.value = null;
  recoloring.value = { calendar: cal, value: cal.color || "#4285f4" };
}

function cancelRecolor() {
  recoloring.value = null;
  recolorError.value = null;
}

// Accept CSS hex forms supported by calendar backends.
const HEX_COLOR_RE = /^#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;

async function confirmRecolor() {
  if (!recoloring.value) return;
  const newColor = recoloring.value.value.trim().toLowerCase();
  if (!newColor || newColor === recoloring.value.calendar.color.toLowerCase()) {
    cancelRecolor();
    return;
  }
  if (!HEX_COLOR_RE.test(newColor)) {
    recolorError.value = "Color must be a hex value like #4285f4 or #4285f4ff.";
    return;
  }
  recolorSaving.value = true;
  recolorError.value = null;
  try {
    await api.updateCalendar(
      recoloring.value.calendar.id,
      recoloring.value.calendar.name,
      newColor,
    );
  } catch (error) {
    recolorError.value = error instanceof Error ? error.message : String(error);
    recolorSaving.value = false;
    return;
  }
  // Close before the potentially slow background refresh.
  recoloring.value = null;
  recolorSaving.value = false;
  showToast("Color updated", "success");
  void calendarStore
    .fetchCalendars()
    .catch((error) => console.error("post-recolor refresh failed:", error));
}

function startRename() {
  if (!contextMenu.value) return;
  const cal = calendarStore.calendars.find(
    (c) => c.id === contextMenu.value!.calendarId,
  );
  closeContextMenu();
  if (!cal) return;
  renameError.value = null;
  renaming.value = { calendar: cal, value: cal.name };
}

function cancelRename() {
  renaming.value = null;
  renameError.value = null;
}

async function confirmRename() {
  if (!renaming.value) return;
  const newName = renaming.value.value.trim();
  if (!newName || newName === renaming.value.calendar.name) {
    cancelRename();
    return;
  }
  renameSaving.value = true;
  renameError.value = null;
  try {
    await api.updateCalendar(
      renaming.value.calendar.id,
      newName,
      renaming.value.calendar.color,
    );
    await calendarStore.fetchCalendars();
    showToast(`Renamed to "${newName}"`, "success");
    renaming.value = null;
  } catch (error) {
    renameError.value = error instanceof Error ? error.message : String(error);
  } finally {
    renameSaving.value = false;
  }
}

async function unsubscribeThisCalendar() {
  if (!contextMenu.value) return;
  const calendarId = contextMenu.value.calendarId;
  const cal = calendarStore.calendars.find((c) => c.id === calendarId);
  const calName = cal?.name || calendarId;
  closeContextMenu();

  if (!confirm(`Unsubscribe from "${calName}"? Local events will be removed.`)) return;

  try {
    await calendarStore.unsubscribeCalendar(calendarId);
    showToast(`Unsubscribed from "${calName}"`, "success");
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    showToast(`Failed to unsubscribe: ${message}`, "error", 5000);
  }
}
</script>

<template>
  <div class="calendar-sidebar">
    <div class="app-sidebar-header">Calendars</div>
    <div class="calendar-list">
      <div
        v-for="cal in calendarStore.calendars"
        :key="cal.id"
        class="calendar-item"
        :class="{ syncing: syncing === cal.id, 'drag-over': canDrop && dropTargetCalendarId === cal.id }"
        :data-testid="`calendar-item-${cal.id}`"
        @contextmenu="onContextMenu($event, cal.id, cal.account_id)"
        @mouseenter="onCalendarItemEnter(cal.id)"
        @mouseleave="onCalendarItemLeave(cal.id)"
        @mouseup="onCalendarItemDrop(cal)"
      >
        <div
          class="calendar-label"
          role="checkbox"
          tabindex="0"
          :aria-checked="!calendarStore.hiddenCalendarIds.includes(cal.id)"
          @click="onLabelClick($event, cal.id)"
          @keydown.space.prevent="calendarStore.toggleCalendarVisibility(cal.id)"
          @keydown.enter.prevent="calendarStore.toggleCalendarVisibility(cal.id)"
        >
          <input
            type="checkbox"
            :checked="!calendarStore.hiddenCalendarIds.includes(cal.id)"
            @click.stop
            @change="calendarStore.toggleCalendarVisibility(cal.id)"
            data-testid="calendar-toggle"
          />
          <span
            class="calendar-color"
            :style="{ backgroundColor: getCalendarColor(cal.color) }"
          ></span>
          <span class="calendar-name-group">
            <span class="calendar-name">{{ cal.name }}</span>
            <span class="calendar-account">{{ getAccountLabel(cal.account_id) }}</span>
          </span>
          <span v-if="syncing === cal.id" class="sync-spinner"></span>
        </div>
      </div>
      <div v-if="calendarStore.calendars.length === 0" class="empty">
        No calendars
      </div>
    </div>

    <Teleport to="body">
      <div
        v-if="contextMenu"
        class="cal-context-menu"
        :style="{ left: contextMenu.x + 'px', top: contextMenu.y + 'px' }"
      >
        <button class="ctx-item" @click="syncThisCalendar" data-testid="calendar-sync">Sync this calendar</button>
        <button class="ctx-item" @click="startRename" data-testid="calendar-rename">Rename…</button>
        <button class="ctx-item" @click="startRecolor" data-testid="calendar-recolor">Change color…</button>
        <button class="ctx-item" @click="unsubscribeThisCalendar" data-testid="calendar-unsubscribe">Unsubscribe</button>
      </div>
    </Teleport>

    <Teleport to="body">
      <div
        v-if="renaming"
        class="cal-rename-overlay"
        data-testid="calendar-rename-modal"
        @click.self="cancelRename"
      >
        <div class="rename-modal">
          <div class="rename-body">
            <h3>Rename Calendar</h3>
            <p class="rename-sub">Renaming will update the calendar on the server.</p>
            <input
              v-model="renaming.value"
              type="text"
              class="rename-input"
              data-testid="calendar-rename-input"
              :disabled="renameSaving"
              placeholder="Calendar name"
              @keyup.enter="confirmRename"
              @keyup.escape="cancelRename"
            />
            <p v-if="renameError" class="rename-error" data-testid="calendar-rename-error">
              {{ renameError }}
            </p>
          </div>
          <div class="rename-footer">
            <button
              class="rename-btn-cancel"
              :disabled="renameSaving"
              data-testid="calendar-rename-cancel"
              @click="cancelRename"
            >
              Cancel
            </button>
            <button
              class="rename-btn-save"
              :disabled="renameSaving || !renaming.value.trim()"
              data-testid="calendar-rename-save"
              @click="confirmRename"
            >
              {{ renameSaving ? "Renaming…" : "Rename" }}
            </button>
          </div>
        </div>
      </div>
    </Teleport>

    <Teleport to="body">
      <div
        v-if="recoloring"
        class="cal-rename-overlay"
        data-testid="calendar-recolor-modal"
        @click.self="cancelRecolor"
      >
        <div class="rename-modal">
          <div class="rename-body">
            <h3>Change color</h3>
            <p class="rename-sub">
              Pick a color for "{{ recoloring.calendar.name }}". CalDAV / JMAP store the exact hex you pick. Microsoft 365 and Google use a fixed palette, so the picked color is approximated and may not match this swatch one-for-one. System calendars (Birthdays, Holidays, etc.) on Microsoft are read-only — the change is kept locally if the server rejects it.
            </p>
            <div class="color-swatches">
              <button
                v-for="entry in PALETTE"
                :key="entry.hex"
                type="button"
                class="color-swatch"
                :class="{ selected: recoloring.value.toLowerCase() === entry.hex.toLowerCase() }"
                :style="{ backgroundColor: entry.hex }"
                :title="entry.name"
                :data-testid="`calendar-color-${entry.hex.slice(1)}`"
                :disabled="recolorSaving"
                @click="recoloring.value = entry.hex"
              ></button>
            </div>
            <input
              v-model="recoloring.value"
              type="text"
              class="rename-input color-input"
              placeholder="#rrggbb"
              data-testid="calendar-color-custom"
              :disabled="recolorSaving"
              @keyup.enter="confirmRecolor"
              @keyup.escape="cancelRecolor"
            />
            <p v-if="recolorError" class="rename-error" data-testid="calendar-recolor-error">
              {{ recolorError }}
            </p>
          </div>
          <div class="rename-footer">
            <button
              class="rename-btn-cancel"
              :disabled="recolorSaving"
              data-testid="calendar-recolor-cancel"
              @click="cancelRecolor"
            >
              Cancel
            </button>
            <button
              class="rename-btn-save"
              :disabled="recolorSaving || !recoloring.value.trim()"
              data-testid="calendar-recolor-save"
              @click="confirmRecolor"
            >
              {{ recolorSaving ? "Saving…" : "Save" }}
            </button>
          </div>
        </div>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.calendar-sidebar {
  height: 100%;
  display: flex;
  flex-direction: column;
  background: var(--color-bg-secondary);
}

.calendar-list {
  flex: 1;
  overflow-y: auto;
  padding: 12px;
}

.calendar-item {
  padding: 4px 0;
}

.calendar-item.syncing {
  opacity: 0.6;
}

.calendar-item.drag-over {
  background: rgba(66, 133, 244, 0.12);
  border-radius: 4px;
  outline: 1px dashed var(--color-accent);
  outline-offset: -1px;
}

.calendar-label {
  display: flex;
  align-items: center;
  gap: 8px;
  cursor: pointer;
  font-size: 13px;
}

.calendar-color {
  width: 10px;
  height: 10px;
  border-radius: 2px;
  flex-shrink: 0;
}

.calendar-name-group {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
  gap: 0;
}

.calendar-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.calendar-account {
  font-size: 10px;
  color: var(--color-text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  line-height: 1.2;
}

.sync-spinner {
  width: 10px;
  height: 10px;
  border: 2px solid var(--color-border);
  border-top-color: var(--color-accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
  flex-shrink: 0;
}

@keyframes spin {
  to { transform: rotate(360deg); }
}

.empty {
  color: var(--color-text-muted);
  font-size: 12px;
  padding: 8px 4px;
}

</style>

<style>
.cal-context-menu {
  position: fixed;
  z-index: 9999;
  background: var(--color-bg-secondary);
  border: 1px solid var(--color-border);
  border-radius: 6px;
  padding: 4px 0;
  min-width: 180px;
  box-shadow: 0 4px 12px rgba(0, 0, 0, 0.3);
}

.cal-context-menu .ctx-item {
  display: block;
  width: 100%;
  padding: 6px 16px;
  text-align: left;
  font-size: 12px;
  color: var(--color-text);
  background: none;
  border: none;
  cursor: pointer;
}

.cal-context-menu .ctx-item:hover {
  background: var(--color-bg-hover);
}

.cal-rename-overlay {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 0, 0, 0.4);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 10000;
}

.rename-modal {
  background: var(--color-bg);
  border: 1px solid var(--color-border);
  border-radius: 8px;
  width: 360px;
  max-width: calc(100% - 32px);
  max-height: 90%;
  overflow: auto;
  box-shadow: 0 8px 32px rgba(0, 0, 0, 0.3);
}

.rename-body {
  padding: 18px 20px 4px;
}

.rename-body h3 {
  margin: 0 0 6px;
  font-size: 15px;
  color: var(--color-text);
}

.rename-sub {
  margin: 0 0 12px;
  font-size: 12px;
  color: var(--color-text-muted);
}

.rename-input {
  width: 100%;
  padding: 8px 10px;
  border: 1px solid var(--color-border);
  border-radius: 4px;
  background: var(--color-bg-secondary);
  color: var(--color-text);
  font-size: 14px;
}

.rename-input:focus {
  outline: none;
  border-color: var(--color-accent);
}

.color-swatches {
  display: grid;
  grid-template-columns: repeat(5, 1fr);
  gap: 8px;
  margin: 12px 0;
}
.color-swatch {
  width: 100%;
  aspect-ratio: 1 / 1;
  border-radius: 6px;
  border: 2px solid transparent;
  cursor: pointer;
  transition: transform 0.08s, border-color 0.12s;
  padding: 0;
}
.color-swatch:hover { transform: scale(1.06); }
.color-swatch.selected {
  border-color: var(--color-text);
}
.color-swatch:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}
.color-input {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  text-transform: lowercase;
}

.rename-error {
  margin: 8px 0 0;
  font-size: 12px;
  color: #dc2626;
}

.rename-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding: 12px 20px 16px;
}

.rename-btn-cancel,
.rename-btn-save {
  padding: 6px 14px;
  border-radius: 4px;
  font-size: 13px;
  cursor: pointer;
}

.rename-btn-cancel {
  background: var(--color-bg-tertiary);
  color: var(--color-text);
  border: 1px solid var(--color-border);
}

.rename-btn-save {
  background: var(--color-accent);
  color: white;
  border: 1px solid var(--color-accent);
}

.rename-btn-save:disabled,
.rename-btn-cancel:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}
</style>
