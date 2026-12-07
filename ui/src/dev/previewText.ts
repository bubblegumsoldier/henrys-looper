//! Browser-only: the text of the preview song, as the editor would hold it. Never in the bundle.
import text from "./fixtures/evening-song.yaml?raw";

export function readFileSync(): string {
  return text;
}
