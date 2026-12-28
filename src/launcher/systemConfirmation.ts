export interface SystemConfirmation {
  ticket: number;
  generation: number;
  title: string;
}

/** Route a native destructive action through the panel's single dialog slot. */
export function presentSystemConfirmation(
  request: SystemConfirmation,
  generation: number,
  show: (options: { onConfirm: () => void; onCancel: () => void }) => boolean,
  reply: (ticket: number, confirmed: boolean) => void,
) {
  let answered = false;
  const settle = (confirmed: boolean) => {
    if (answered) return;
    answered = true;
    reply(request.ticket, confirmed);
  };
  if (generation === 0 || request.generation !== generation || !show({
    onConfirm: () => settle(true),
    onCancel: () => settle(false),
  })) settle(false);
}
