class ToastState {
  message = $state('');
  visible = $state(false);
  #timer: ReturnType<typeof setTimeout> | undefined;

  show(message: string) {
    this.message = message;
    this.visible = true;
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = setTimeout(() => {
      this.visible = false;
    }, 2200);
  }
}

export const toastState = new ToastState();

export function toast(message: string) {
  toastState.show(message);
}
