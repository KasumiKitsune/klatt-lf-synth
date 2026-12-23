export type ScrollSyncListener = (scrollLeft: number, viewportWidth: number) => void;

export interface ScrollSyncScrollerApi {
  scrollTo: (left: number) => void;
  jumpToPlayhead: (resumeFollow?: boolean) => void;
}

export interface ScrollSync {
  getScrollLeft: () => number;
  getViewportWidth: () => number;
  emitScroll: (nextLeft: number, viewportWidth?: number) => void;
  subscribe: (fn: ScrollSyncListener) => () => void;
  registerScroller: (el: HTMLDivElement | null, api?: ScrollSyncScrollerApi) => void;
  requestScrollTo: (left: number) => void;
  requestJumpToPlayhead: (resumeFollow?: boolean) => void;
}

/**
 * 同步横向滚动控制器（零 React setState），用于在 PianoRoll、速度轨与自动化轨之间
 * 无延迟镜像 scrollLeft，并统一托管程序化滚动与跳转播放指针请求。
 */
export function createScrollSync(): ScrollSync {
  let scrollLeft = 0;
  let viewportWidth = 0;
  let scrollerEl: HTMLDivElement | null = null;
  let scrollerApi: ScrollSyncScrollerApi | undefined;
  const listeners = new Set<ScrollSyncListener>();

  return {
    getScrollLeft: () => scrollLeft,
    getViewportWidth: () => viewportWidth,

    emitScroll: (nextLeft: number, nextViewportWidth?: number) => {
      const safeLeft = Number.isFinite(nextLeft) ? nextLeft : scrollLeft;
      const safeWidth =
        nextViewportWidth !== undefined && Number.isFinite(nextViewportWidth)
          ? nextViewportWidth
          : viewportWidth;
      if (safeLeft === scrollLeft && safeWidth === viewportWidth) return;
      scrollLeft = safeLeft;
      viewportWidth = safeWidth;
      for (const listener of listeners) {
        listener(scrollLeft, viewportWidth);
      }
    },

    subscribe: (fn: ScrollSyncListener) => {
      listeners.add(fn);
      return () => {
        listeners.delete(fn);
      };
    },

    registerScroller: (el: HTMLDivElement | null, api?: ScrollSyncScrollerApi) => {
      scrollerEl = el;
      scrollerApi = el ? api : undefined;
    },

    requestScrollTo: (left: number) => {
      if (!Number.isFinite(left)) return;
      if (scrollerApi) {
        scrollerApi.scrollTo(left);
      } else if (scrollerEl) {
        const maxScroll = Math.max(0, scrollerEl.scrollWidth - scrollerEl.clientWidth);
        scrollerEl.scrollLeft = Math.max(0, Math.min(maxScroll, Math.round(left)));
      }
    },

    requestJumpToPlayhead: (resumeFollow = true) => {
      scrollerApi?.jumpToPlayhead(resumeFollow);
    },
  };
}
