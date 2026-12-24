import { aspect } from "@i3cm/lib";

/**
 * How a document is shown in every view of this module; `md` links to images as
 * `images/<name>/<name>`, and a frozen document to its loose images as `loose-images/<name>/<name>`.
 */
const documentNode = {
  attributes: { title: "title", date: "documentDate", sender: "sender", file: "_content.filename", concerns: "concerns.count()" },
  files: { "{_content.filename}": "_content", "text.md": "_texts.md", "text.plain.md": "_texts.mdplain" },
  subNodes: { images: { path: "images", folder: true }, "loose-images": { path: "looseImages", folder: true } },
  tabs: { concerns: { path: "concerns" }, binders: { path: "binders" } },
};

/** An image of a document: a folder named like the image, holding the image file. */
const imageNode = {
  attributes: { name: "name", page: "page", caption: "caption" },
  files: { "{name}": "_content" },
};

/** Filing by document date: one folder per year, then per month; undated documents in the empty group. */
export const filing = aspect("filing", {
  entry: { type: "dms:Document", groupBy: ["documentDate.toString().substring(0, 4)", "documentDate.toString().substring(0, 7)"] },
  nodes: { "dms:Document": documentNode, "dms:Image": imageNode },
});

/** Documents by sender; documents without sender in the empty group. */
export const senders = aspect("senders", {
  entry: { type: "dms:Document", groupBy: ["sender"] },
  nodes: { "dms:Document": documentNode, "dms:Image": imageNode },
});

/** To file: documents without a document date, still to be filed (until 0.6.0-alpha.3 named `inbox`). */
export const unfiled = aspect("unfiled", {
  entry: { type: "dms:Document", where: "documentDate.empty() and archiveId.empty()" },
  nodes: { "dms:Document": documentNode, "dms:Image": imageNode },
});

/** Binders by first letter, with their documents (`items`); files copied into a binder's folder become documents in it. */
export const binders = aspect("binders", {
  entry: { type: "dms:Binder", groupBy: ["name.substring(0, 1).upper()"] },
  nodes: {
    "dms:Binder": {
      attributes: { name: "name", documentCount: "items.count()" },
      subNodes: { documents: { path: "items", folder: true, dropType: "dms:Document" } },
      tabs: { documents: { path: "items", columns: { title: "title", date: "documentDate", sender: "sender", file: "_content.filename" } } },
    },
    "dms:Document": documentNode,
    "dms:Image": imageNode,
  },
});

/**
 * Scan sources by first letter, with their imported documents as sub-nodes and tab; the tab's
 * column `arrived` (sortable) shows the last import, which the source no longer keeps itself.
 */
export const sources = aspect("sources", {
  entry: { type: "dms:ScanSource", groupBy: ["name.substring(0, 1).upper()"] },
  nodes: {
    "dms:ScanSource": {
      attributes: { name: "name", location: "location", documentCount: "imports.count()" },
      subNodes: { imports: { path: "imports" } },
      tabs: { imports: { path: "imports", columns: { title: "title", date: "documentDate", sender: "sender", file: "_content.filename", arrived: "_createdAt" } } },
    },
    "dms:Document": documentNode,
    "dms:Image": imageNode,
  },
});

/**
 * Inbound channels by kind, with their state and the documents that arrived through them
 * (`arrivals`; documents of a scan source stored before 0.6.0 show once `upgradeStock` set their
 * `channel`). The channel keeps no times: the last delivery is the newest document, shown by the
 * column `arrived` of the tab `arrivals` (sortable).
 */
export const channels = aspect("channels", {
  entry: { type: "dms:Channel", groupBy: ["kind"] },
  nodes: {
    "dms:Channel": {
      attributes: {
        name: "name", kind: "kind", state: "state", location: "location", documentCount: "arrivals.count()",
      },
      subNodes: { arrivals: { path: "arrivals" } },
      tabs: { arrivals: { path: "arrivals", columns: { title: "title", date: "documentDate", sender: "sender", file: "_content.filename", arrived: "_createdAt" } } },
    },
    "dms:Document": documentNode,
    "dms:Image": imageNode,
  },
});

/**
 * Inbound channels with a fault (`dms:ChannelFault`), by kind: the channel's name and state, the
 * last error, since when and how often in a row. A fault goes with the next report that the stream
 * works, an import into the channel, or `resolveChannel`.
 */
export const channelFaults = aspect("channelFaults", {
  entry: { type: "dms:ChannelFault", groupBy: ["kind"] },
  nodes: {
    "dms:ChannelFault": {
      attributes: {
        name: "name", state: "state", code: "code", text: "text", since: "since", lastAt: "lastAt",
        run: "run", reportedBy: "reportedBy",
      },
    },
  },
});

/**
 * Inbound channels with items refused for good (`dms:RejectedCases`), by kind: how many are open
 * and when the last one was reported. A person clears them once they are dealt with.
 */
export const rejectedCases = aspect("rejectedCases", {
  entry: { type: "dms:RejectedCases", groupBy: ["kind"] },
  nodes: {
    "dms:RejectedCases": {
      attributes: { name: "name", state: "state", open: "open", reportedAt: "reportedAt" },
    },
  },
});

/** A rendering record: the attempt, and its document as a sub-node (records still without `md`). */
const renderRecordNode = {
  attributes: {
    mediaType: "mediaType", stage: "mdStage", outcome: "mdOutcome", tool: "mdTool",
    toolVersion: "mdToolVersion", tries: "mdTries", triedAt: "mdTriedAt", pages: "mdPages",
    chars: "mdChars", tables: "mdTables", note: "mdNote", imagesPending: "imagesPending", documentId: "documentId",
  },
  subNodes: { document: { path: "document" } },
};

/** A rendering record as above, with docling after an earlier stage. */
const renderedRecordNode = {
  attributes: {
    mediaType: "mediaType", stage: "mdStage", outcome: "mdOutcome", tool: "mdTool",
    toolVersion: "mdToolVersion", tries: "mdTries", triedAt: "mdTriedAt", pages: "mdPages",
    chars: "mdChars", tables: "mdTables", note: "mdNote", imagesPending: "imagesPending",
    doclingOutcome: "doclingOutcome", doclingTries: "doclingTries", doclingBacklog: "doclingBacklog",
    doclingNote: "doclingNote", documentId: "documentId",
  },
  subNodes: { document: { path: "document" } },
};

/**
 * Rendering records by outcome, then tool family: what the renderers did and how well (for
 * clerks, who read the records). The document is a sub-node of its record.
 */
export const rendering = aspect("rendering", {
  entry: { type: "dms:RenderRecord", groupBy: ["mdOutcome", "mdStage"] },
  nodes: { "dms:RenderRecord": renderedRecordNode, "dms:Document": documentNode, "dms:Image": imageNode },
});

/** Work list: rendering records of documents still without `md` that some renderer can handle. */
export const untextured = aspect("untextured", {
  entry: { type: "dms:RenderRecord", where: "@needsMd" },
  nodes: { "dms:RenderRecord": renderRecordNode, "dms:Document": documentNode, "dms:Image": imageNode },
});
