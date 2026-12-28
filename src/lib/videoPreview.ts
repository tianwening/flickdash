/**
 * WebKit (`WKWebView`) only paints a video frame once enough media data is
 * decoded. `preload="metadata"` stops at readyState 1 and leaves the video
 * black until playback starts, so ask for the first frame and nudge a tiny
 * seek when the platform still refuses to decode ahead of time.
 */
export const VIDEO_PRELOAD = "auto";

/** Wait this long before asking the backend for a cover thumbnail, so holding
 * an arrow key through a list of videos does not generate one for each row. */
export const VIDEO_POSTER_DELAY_MS = 120;

/** Wait this long after the listing settles before pre-warming covers for the
 * videos on screen, so typing or scrolling never queues wasted decodes. */
export const VIDEO_POSTER_WARM_DELAY_MS = 250;

/** Upper bound on covers pre-generated per settled viewport. */
export const VIDEO_POSTER_WARM_LIMIT = 4;

type VideoCoverEvent = {
  currentTarget: Pick<HTMLVideoElement, "currentTime" | "readyState">;
};

export function primeVideoCover(event: VideoCoverEvent): void {
  const video = event.currentTarget;
  if (video.currentTime === 0 && video.readyState < 2) {
    video.currentTime = 0.01;
  }
}
