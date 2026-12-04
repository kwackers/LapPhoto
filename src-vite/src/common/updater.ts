import { computed, ref, type Ref } from 'vue';

// LapPhoto releases are installed manually. Keep the main window interface,
// with no updater plugin, network check, stored update or install path.
export function useAppUpdater(localeMsg: Ref<any>, _options: { toastPlacement?: string; silent?: boolean } = {}) {
  const disabled = computed(() => localeMsg.value.settings.about.auto_update.disabled);
  const noUpdate = async (..._args: unknown[]) => {};
  return {
    updateAvailable: ref(false), isCheckingUpdate: ref(false), isInstallingUpdate: ref(false),
    isUpdateReadyToRestart: ref(false), isReleaseNoteVisible: ref(false), updateVersion: ref(''),
    isDownloadingUpdate: ref(false), downloadPercent: ref<number | null>(null), checkError: ref(''),
    updateButtonTooltip: disabled, updateButtonText: disabled,
    downloadProgressLabel: computed(() => ''), isUpdateActionEnabled: computed(() => false),
    checkForUpdates: noUpdate, installAvailableUpdate: noUpdate, handleUpdateAction: noUpdate,
  };
}
