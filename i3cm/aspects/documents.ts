import { aspect } from "@i3cm/lib";

/** Filing by document date: one folder per year, then per month. */
export const filing = aspect("filing", {
  entry: { type: "dms:Document", groupBy: ["documentDate.toString().substring(0, 4)", "documentDate.toString().substring(0, 7)"] },
  nodes: { "dms:Document": {
      attributes: { title: "title", date: "documentDate", sender: "sender", concerns: "concerns.count()" },
      files: { "{filename}": "_content", "text.txt": "_texts.plain", "ocr.txt": "_texts.ocr" },
      tabs: { concerns: { path: "concerns" } },
    } },
});

/** Documents by sender. */
export const senders = aspect("senders", {
  entry: { type: "dms:Document", groupBy: ["sender"] },
  nodes: { "dms:Document": {
      attributes: { title: "title", date: "documentDate", sender: "sender", concerns: "concerns.count()" },
      files: { "{filename}": "_content", "text.txt": "_texts.plain", "ocr.txt": "_texts.ocr" },
      tabs: { concerns: { path: "concerns" } },
    } },
});

/** Inbox: documents without a document date, still to be filed. */
export const inbox = aspect("inbox", {
  entry: { type: "dms:Document", where: "documentDate.empty()" },
  nodes: { "dms:Document": {
      attributes: { title: "title", date: "documentDate", sender: "sender", concerns: "concerns.count()" },
      files: { "{filename}": "_content", "text.txt": "_texts.plain", "ocr.txt": "_texts.ocr" },
      tabs: { concerns: { path: "concerns" } },
    } },
});

/** Binders by first letter; files copied into a binder's folder become documents concerning it. */
export const binders = aspect("binders", {
  entry: { type: "dms:Binder", groupBy: ["name.substring(0, 1).upper()"] },
  nodes: {
    "dms:Binder": {
      attributes: { name: "name", documentCount: "documents.count()" },
      subNodes: { documents: { path: "documents", folder: true, dropType: "dms:Document" } },
      tabs: { documents: { path: "documents", columns: { title: "title", date: "documentDate", sender: "sender" } } },
    },
    "dms:Document": {
      attributes: { title: "title", date: "documentDate", sender: "sender", concerns: "concerns.count()" },
      files: { "{filename}": "_content", "text.txt": "_texts.plain", "ocr.txt": "_texts.ocr" },
      tabs: { concerns: { path: "concerns" } },
    },
  },
});
