// SPDX-License-Identifier: Apache-2.0
// One navigation handoff. No files are persisted or put into the URL.
export const pending = $state<{batch:{ files: File[]; cell:string } | null}>({batch:null});
