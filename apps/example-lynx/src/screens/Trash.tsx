import { lengthText, recordingDate, recordingTime } from "@plaud/example-core";
import { confirm } from "../host/dialogs";
import { language, texts } from "../texts";
import { useApp, useAppState } from "../ui/AppProvider";
import { Control } from "../ui/Control";
import { Screen } from "../ui/Screen";
import { Section } from "../ui/Section";
import { Txt } from "../ui/Txt";
import { useAction } from "../ui/useAction";

export function TrashScreen() {
  const { model } = useApp();
  const { library } = useAppState();
  const { isBusy, run } = useAction();
  const trashed = library.filter((recording) => recording.state === "trashed").reverse();
  const empty = (): void =>
    run(async () => {
      const isSure = await confirm({
        title: texts.emptyTrashTitle(trashed.length),
        message: texts.emptyTrashText,
        action: texts.delete,
      });
      if (isSure) await model.emptyTrash();
    });

  return (
    <Screen
      action={trashed.length > 0 ? { label: texts.emptyTrash, onTap: empty } : null}
      hasBack
      title={texts.trash}
    >
      {trashed.length === 0 ? (
        <Txt className="secondary centered">{texts.trashEmpty}</Txt>
      ) : (
        <Section note={texts.trashNote}>
          {trashed.map((recording) => {
            const { sessionId, size } = recording;
            const date = recordingDate(sessionId, language);
            const name = recording.title ?? date;
            const time = recordingTime(sessionId, language);
            return (
              <view className="row" key={sessionId}>
                <view className="row-main">
                  <Txt className="row-title" maxLines={2}>
                    {name}
                  </Txt>
                  <Txt className="secondary">
                    {`${recording.title === null ? "" : `${date} · `}${time} · ${lengthText(size, recording, texts)}`}
                  </Txt>
                </view>
                <Control
                  className="header-action"
                  isDisabled={isBusy}
                  label={`${texts.restore}, ${name}`}
                  onTap={() => run(() => model.restore(sessionId))}
                >
                  <Txt className="link-label">{texts.restore}</Txt>
                </Control>
              </view>
            );
          })}
        </Section>
      )}
    </Screen>
  );
}
