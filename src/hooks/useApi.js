import { invoke } from "@tauri-apps/api/core";

export function useApi() {
  const call = (cmd, args) => invoke(cmd, args);
  return { call };
}
