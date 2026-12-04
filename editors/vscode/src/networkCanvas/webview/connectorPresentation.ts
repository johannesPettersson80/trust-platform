export function discoveryConfidenceLabel(value: string): string {
  switch (token(value)) {
    case "confirmed":
      return "Confirmed";
    case "likely":
      return "Likely";
    case "port_reachable":
      return "Port reachable only";
    case "unavailable":
      return "Not verified";
    default:
      return labelFromToken(value);
  }
}

export function discoverySourceLabel(value: string): string {
  switch (token(value)) {
    case "tcp_connect":
      return "Known address";
    case "mdns":
      return "Network discovery";
    case "broadcast":
      return "Network scan";
    case "runtime":
      return "Runtime scan";
    default:
      return labelFromToken(value);
  }
}

function token(value: string): string {
  return String(value || "unknown").trim().toLowerCase();
}

function labelFromToken(value: string): string {
  return token(value)
    .split("_")
    .filter(Boolean)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(" ") || "Unknown";
}
