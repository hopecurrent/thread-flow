// SPDX-License-Identifier: LicenseRef-Proprietary
// The script of thread-flow's screen. It decides nothing: the page
// (src/page.rs) carries a link or a form for each
// of the four moves, inside its nav, and this script makes one of them when
// the person presses an arrow key: up, down, left, or right. Where the page
// has a box for the person's words (sections 12 and 13), Enter sends them
// and Esc takes the no back. Enter on a card with no box opens its task
// among its parts, through the card's own link, and Esc there goes back to
// the card. F5 asks the shell to put its sandbox back to the first state. The script swaps the new page in without a reload, and
// asks for the page again every few seconds so that a move a session makes
// shows up.
(() => {
  'use strict';

  // Milliseconds between two looks for a change.
  const LOOK = 3000;
  // The most moves that wait their turn; a key held longer adds no more.
  const QUEUE_MOST = 8;

  const KEYS = {
    ArrowUp: 'up',
    ArrowDown: 'down',
    ArrowLeft: 'left',
    ArrowRight: 'right',
  };

  let busy = false;
  let shown = null;
  // The last place in the pass, for Esc in the levels to go back to.
  let card = document.body.className === 'pass' ? location.pathname : '/';

  // The box for the person's words, when the page has one.
  const box = () => document.querySelector('textarea[name="words"]');

  // Puts a page's text in place of this one, and keeps the address in step.
  function swap(text, url) {
    const next = new DOMParser().parseFromString(text, 'text/html');
    const was = document.querySelector('.list');
    const top = was ? was.scrollTop : 0;
    document.title = next.title;
    document.body.className = next.body.className;
    document.body.innerHTML = next.body.innerHTML;
    const list = document.querySelector('.list');
    if (list) {
      list.scrollTop = top;
    }
    history.replaceState(null, '', url);
    shown = text;
    if (document.body.className === 'pass') {
      card = location.pathname;
    }
    settle();
  }

  // Brings the task the person is on into view, and tells a screen reader.
  // A box for words takes the keyboard at once.
  function settle() {
    const words = box();
    if (words) {
      words.focus();
      return;
    }
    const here = document.querySelector('[aria-current]');
    if (here) {
      here.focus({ preventScroll: true });
      here.scrollIntoView({ block: 'nearest' });
    }
  }

  // The moves still to make, in order. Each entry finds its link or its form
  // on the page as it is when its turn comes.
  const queue = [];

  // Follows one link or one form of the page, and then the ones that came
  // in meanwhile, one at a time.
  function follow(find) {
    if (queue.length < QUEUE_MOST) {
      queue.push(find);
    }
    if (!busy) {
      run();
    }
  }

  async function run() {
    busy = true;
    try {
      while (queue.length) {
        const el = queue.shift()();
        if (el) {
          const words = box();
          const reply =
            el.tagName === 'FORM'
              ? await fetch(el.action, { method: 'POST', body: words ? words.value : '' })
              : await fetch(el.href);
          swap(await reply.text(), reply.url);
        }
      }
    } catch (e) {
      location.reload();
    } finally {
      busy = false;
    }
  }

  // F5: the sandbox goes back to its first state, and the page to the
  // start. A shell with no sandbox has no such thing, and the page loads
  // again as it is.
  async function reset() {
    if (busy) {
      return;
    }
    busy = true;
    try {
      const reply = await fetch('/reset', { method: 'POST' });
      if (reply.ok) {
        swap(await reply.text(), reply.url);
      } else {
        location.reload();
      }
    } catch (e) {
      location.reload();
    } finally {
      busy = false;
    }
  }

  // Makes the move the page has for one direction, if it has one.
  function move(dir) {
    const find = () => document.querySelector('nav .' + dir);
    if (!find() && !busy) {
      return false;
    }
    follow(find);
    return true;
  }

  // The four arrow keys make the four moves. A key held down runs along a
  // list of the levels; in the pass it counts once, so that holding a key
  // never answers a second task.
  //
  // In the box for words, Enter sends and Esc takes the no back; Shift and
  // Enter start a new line. Once the box holds words, the arrow keys move
  // within them.
  addEventListener('keydown', (e) => {
    if (e.key === 'F5') {
      e.preventDefault();
      if (!e.repeat) {
        reset();
      }
      return;
    }
    if (e.ctrlKey || e.altKey || e.metaKey || e.isComposing) {
      return;
    }
    const words = box();
    if (words && e.target === words) {
      // The page's own move for sending, when it has one: an answer needs
      // words. Without one, going on sends the words with the no.
      const send = document.querySelector('nav .send');
      if (e.key === 'Enter' && !e.shiftKey) {
        e.preventDefault();
        if (!e.repeat && !(send && words.value.trim() === '')) {
          move(send ? 'send' : 'down');
        }
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        if (send) {
          words.value = '';
        } else {
          follow(() => document.querySelector('nav a.left, nav a.right'));
        }
        return;
      }
      if (words.value !== '') {
        return;
      }
    }
    // Enter goes on with a yes that is pending, as it sends the words of a
    // box. On a card with nothing pending it opens the card's own link, and
    // on a task of a list that needs the person it follows that task's link.
    if (e.key === 'Enter' && !e.repeat) {
      e.preventDefault();
      const here = document.querySelector('.card [aria-current], .tile.needs [aria-current]');
      if (document.querySelector('[data-pending]')) {
        move('down');
      } else if (here) {
        follow(() => here);
      }
      return;
    }
    if (e.key === 'Escape' && document.body.className === 'levels') {
      e.preventDefault();
      follow(() => ({ tagName: 'A', href: card }));
      return;
    }
    const dir = KEYS[e.key];
    if (!dir) {
      return;
    }
    e.preventDefault();
    if (e.repeat && document.body.className !== 'levels') {
      return;
    }
    move(dir);
  });

  // A link or a button of the page, when something does press one.
  addEventListener('click', (e) => {
    const a = e.target.closest('a');
    if (a && a.origin === location.origin) {
      e.preventDefault();
      follow(() => a);
    }
  });
  addEventListener('submit', (e) => {
    e.preventDefault();
    follow(() => e.target);
  });

  // Looks for a change: the same page again, swapped in only when it differs.
  setInterval(async () => {
    if (busy || document.hidden || document.body.className === 'notice' || box()) {
      return;
    }
    try {
      const reply = await fetch(location.href);
      const text = await reply.text();
      if (busy) {
        return;
      }
      if (shown === null) {
        shown = text;
      } else if (text !== shown) {
        swap(text, location.href);
      }
    } catch (e) {
      // The program is not answering; the page stays as it is.
    }
  }, LOOK);

  settle();
})();
