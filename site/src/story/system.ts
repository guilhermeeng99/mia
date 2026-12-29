// The two systems MIA runs on differ in the first key and in the file to download.
export type System = "windows" | "mac";

/** The visitor's system from `navigator.platform`. Anything that is not a Mac counts as Windows. */
export const systemOf = (platform: string): System => (/mac/i.test(platform) ? "mac" : "windows");
