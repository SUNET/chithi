<script setup lang="ts">
import { computed, nextTick, ref, useId, watch } from "vue";
import { useRoute } from "vue-router";
import ArchivedGraphNotice from "@/components/calendar/ArchivedGraphNotice.vue";
import { parseCalendarDay } from "@/lib/calendar-days";
import { useAccountsStore } from "@/stores/accounts";
import { useCalendarStore } from "@/stores/calendar";

defineProps<{ mobile?: boolean }>();

const route = useRoute();
const calendarStore = useCalendarStore();
const accountsStore = useAccountsStore();
const panelId = useId();
const trigger = ref<HTMLButtonElement | null>(null);
const closeButton = ref<HTMLButtonElement | null>(null);
const showDetails = ref(false);

const isCalendar = computed(() => route.name === "calendar");
const refreshLabel = computed(() => {
  if (!isCalendar.value || !calendarStore.loading) return "";
  if (!calendarStore.navigationPending) return "Refreshing calendar…";
  const date = parseCalendarDay(calendarStore.currentDate);
  return `Loading ${date.toLocaleDateString(undefined, { month: "long", year: "numeric" })}…`;
});
const issues = computed(() => [
  ...accountsStore.accounts.flatMap((account) => {
    if (!account.enabled) return [];
    const errors = [
      calendarStore.syncSignInRequired.get(account.id)?.error,
      calendarStore.syncErrors[account.id],
    ];
    return errors.filter(Boolean).map((error) => `${account.display_name}: ${error}`);
  }),
  ...calendarStore.displayErrors,
]);
const expiredAccounts = computed(() => accountsStore.accounts.filter((account) =>
  account.enabled && calendarStore.syncSignInRequired.has(account.id),
));
const hasSignInNotice = computed(() => expiredAccounts.value.some((account) =>
  !calendarStore.syncSignInRequired.get(account.id)?.dismissed,
));
const hasArchiveNotice = computed(() =>
  calendarStore.unacknowledgedArchivedGraphCalendars.length > 0 ||
  Boolean(calendarStore.archivedGraphCalendarsError || calendarStore.archivedGraphAcknowledgementError),
);
const showIndicator = computed(() => isCalendar.value && Boolean(
  issues.value.length || expiredAccounts.value.length || calendarStore.loadError ||
  calendarStore.unverifiedSeriesIds.length || calendarStore.unresolvedOccurrences.length ||
  hasArchiveNotice.value,
));
const showPanel = computed(() => showIndicator.value && (showDetails.value || hasSignInNotice.value));

watch(showIndicator, (visible) => {
  if (!visible) showDetails.value = false;
});

function dismiss() {
  for (const account of expiredAccounts.value) {
    const notice = calendarStore.syncSignInRequired.get(account.id);
    if (notice) notice.dismissed = true;
  }
  showDetails.value = false;
}

function closePanel() {
  dismiss();
  trigger.value?.focus();
}

async function toggleDetails() {
  if (showDetails.value) {
    closePanel();
  } else {
    showDetails.value = true;
    await nextTick();
    closeButton.value?.focus();
  }
}
</script>

<template>
  <span v-if="refreshLabel" class="calendar-refresh" :class="{ mobile }" role="status" :title="refreshLabel">
    <span class="refresh-spinner" aria-hidden="true"></span>
    <span class="refresh-label">{{ refreshLabel }}</span>
  </span>
  <button
    v-if="showIndicator"
    ref="trigger"
    type="button"
    class="issues-trigger"
    :class="{ mobile, expired: expiredAccounts.length }"
    :aria-expanded="showPanel"
    :aria-controls="showPanel ? panelId : undefined"
    :aria-label="expiredAccounts.length ? 'Calendar issues: sign-in expired' : 'Calendar issues'"
    @click="toggleDetails"
  >
    <span v-if="mobile" class="issue-badge" aria-hidden="true">!</span>
    <template v-else>{{ expiredAccounts.length ? "Calendar sign-in expired" : "Calendar issues" }}</template>
  </button>

  <Teleport to="body">
    <section
      v-if="showPanel"
      :id="panelId"
      class="issues-panel"
      :class="{ mobile, expired: expiredAccounts.length }"
      :aria-labelledby="`${panelId}-title`"
      @keydown.escape.stop="closePanel"
    >
      <header :role="hasSignInNotice ? 'alert' : undefined">
        <h2 :id="`${panelId}-title`">{{ expiredAccounts.length ? "Calendar sign-in expired" : "Calendar issues" }}</h2>
        <p v-if="expiredAccounts.length">
          Sign in again to resume syncing {{ expiredAccounts.map((account) => account.display_name).join(", ") }}.
        </p>
        <p v-else>Some calendar events may be missing or out of date.</p>
      </header>
      <div v-if="showDetails" class="issue-details">
        <p v-if="calendarStore.loadError" role="alert">
          {{ calendarStore.loadError }}
          <button type="button" class="detail-action" :disabled="calendarStore.loading" @click="calendarStore.retryNavigation()">Retry</button>
        </p>
        <p v-if="calendarStore.unverifiedSeriesIds.length">
          {{ calendarStore.unverifiedSeriesIds.length }} recurring series need a provider refresh.
          Cached dates may be outdated or missing. Sync calendars to verify them.
        </p>
        <p v-if="calendarStore.unresolvedOccurrences.length">
          {{ calendarStore.unresolvedOccurrences.length }} recurring event(s) could not be placed.
          Some recurring dates may be incomplete until verified.
          <button
            type="button"
            class="detail-action"
            :disabled="calendarStore.repairingOccurrences || calendarStore.repairRetryAt !== null"
            @click="calendarStore.repairIncompleteOccurrences()"
          >{{ calendarStore.repairingOccurrences ? 'Verifying…' : 'Verify with provider' }}</button>
          <span v-if="calendarStore.repairRetryAt !== null">
            Graph is throttling verification. Try again after {{ new Date(calendarStore.repairRetryAt).toLocaleString() }}.
          </span>
        </p>
        <ArchivedGraphNotice
          v-if="hasArchiveNotice"
          :calendars="calendarStore.unacknowledgedArchivedGraphCalendars"
          :error="calendarStore.archivedGraphCalendarsError"
          :acknowledgement-error="calendarStore.archivedGraphAcknowledgementError"
          :acknowledging="calendarStore.acknowledgingArchivedGraphCalendars"
          @retry="calendarStore.retryNavigation()"
          @acknowledge="calendarStore.acknowledgeArchivedGraphCalendars()"
        />
        <ul v-if="issues.length" class="issue-list" tabindex="0" aria-label="Issue details">
          <li v-for="(issue, index) in issues" :key="index">{{ issue }}</li>
        </ul>
      </div>
      <footer>
        <button ref="closeButton" type="button" class="panel-action" @click="closePanel">
          {{ expiredAccounts.length && !showDetails ? "Dismiss" : "Close" }}
        </button>
        <RouterLink v-if="expiredAccounts.length" :to="{ name: 'settings' }" class="panel-action settings-link" @click="dismiss">
          Open Settings
        </RouterLink>
      </footer>
    </section>
  </Teleport>
</template>

<style scoped>
.calendar-refresh {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  white-space: nowrap;
}

.refresh-spinner {
  width: 11px;
  height: 11px;
  border: 1.5px solid var(--color-border);
  border-top-color: var(--color-accent);
  border-radius: 50%;
}

@media (prefers-reduced-motion: no-preference) {
  .refresh-spinner {
    animation: calendar-refresh-spin 0.8s linear infinite;
  }
}

@keyframes calendar-refresh-spin {
  to { transform: rotate(360deg); }
}

.calendar-refresh.mobile {
  position: absolute;
  top: 6px;
  left: 3px;
  z-index: 2;
  pointer-events: none;
}

.calendar-refresh.mobile .refresh-label {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
}

.issues-trigger {
  color: var(--color-warning-text);
  border-radius: var(--radius);
  padding: 3px 6px;
  white-space: nowrap;
  font-weight: 600;
}

.issues-trigger:hover,
.issues-trigger[aria-expanded="true"] {
  background: var(--color-bg-hover);
}

.issues-trigger.mobile {
  position: absolute;
  inset: 0 0 auto auto;
  min-width: 24px;
  min-height: 28px;
  padding: 0;
  z-index: 2;
}

.issue-badge {
  display: inline-grid;
  place-items: center;
  width: 15px;
  height: 15px;
  border-radius: 50%;
  background: var(--color-bg);
  border: 1px solid currentColor;
  font-size: 11px;
}

.issues-trigger.expired {
  color: var(--color-danger-text);
}

.issues-panel {
  position: fixed;
  z-index: 900;
  right: 12px;
  bottom: 40px;
  width: min(390px, calc(100vw - 24px));
  max-height: 60vh;
  overflow: auto;
  padding: 14px;
  border: 1px solid var(--color-border);
  border-top: 3px solid var(--color-warning);
  border-radius: var(--radius);
  background: var(--color-bg);
  box-shadow: var(--shadow-mdl);
  color: var(--color-text);
  font-size: 13px;
  overflow-wrap: anywhere;
}

.issues-panel.expired {
  border-top-color: var(--color-danger);
}

.issues-panel.mobile {
  bottom: calc(var(--mobile-tab-bar-h) + 8px);
}

:global([data-platform="android"]) .issues-panel.mobile {
  bottom: calc(var(--mobile-tab-bar-h-android) + 8px);
}

h2 {
  font-size: 14px;
  margin: 0 0 4px;
}

p {
  margin: 0;
  color: var(--color-text-secondary);
}

.issue-details {
  display: grid;
  gap: 10px;
  margin-top: 12px;
}

.detail-action {
  margin-left: 4px;
  color: var(--color-accent);
  text-decoration: underline;
}

.detail-action:disabled {
  opacity: 0.6;
  cursor: wait;
}

.issue-list {
  padding-inline-start: 20px;
}

li + li {
  margin-top: 6px;
}

footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 12px;
}

.panel-action {
  padding: 6px 10px;
  border: 1px solid var(--color-border);
  border-radius: var(--radius);
}

.panel-action:hover {
  background: var(--color-bg-hover);
}

.settings-link {
  color: var(--color-accent);
  font-weight: 600;
  text-decoration: none;
}
</style>
