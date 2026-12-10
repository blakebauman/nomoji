import type { AppInfo } from "@nomoji/ipc";

/** Describes the running core, or why it could not be reached. */
export async function describeApp(appInfo: () => Promise<AppInfo>): Promise<string> {
  try {
    const { name, version } = await appInfo();
    return `${name} ${version}`;
  } catch (error) {
    return `Could not reach the NOMOJI core: ${error instanceof Error ? error.message : String(error)}`;
  }
}
