import { defineMessages } from "@/i18n"

export const tokensMessages = defineMessages({
  en: {
    title: "API tokens",
    description:
      "Tokens let an agent (MCP) or the remote CLI use the panel. A customer token only sees that customer's subscriptions.",
    add: "Create token",
    connection: "Connect an agent",
    footnote: {
      before:
        "Admin tokens reach the whole panel; a customer token only sees that customer's subscriptions. Agents connect over MCP, see the ",
      link: "connection details",
      after: ".",
    },
    disable: "Disable",
    enable: "Enable",
    empty: {
      title: "No tokens yet",
      description:
        "Create a token to let an agent (MCP) or the remote CLI use the panel.",
    },
    search: "Search by name",
    filter: {
      scope: "Scope",
      customer: "Customer",
      status: "Status",
      enabled: "Enabled",
      disabled: "Disabled",
      expired: "Expired",
    },
    columns: {
      name: "Name",
      scope: "Scope",
      owner: "Owner",
      key: "Key",
      created: "Created",
      lastUsed: "Last used",
      expires: "Expires",
      enabled: "Enabled",
    },
    expired: "Expired",
    enabledFor: (name: string) => `Enabled: ${name}`,
    admin: "Admin (everything)",
    customer: (name: string) => `Customer: ${name}`,
    never: "Never",
    revoke: "Revoke",
    actionsFor: (name: string) => `Actions for ${name}`,
    created: (name: string) => `Token ${name} created`,
    revoked: (name: string) => `Token ${name} revoked`,
    form: {
      title: "Create API token",
      namePlaceholder: "e.g. claude-laptop",
      description: "The token is shown once, right after it is created.",
      name: "Name",
      nameHint:
        "1-40 characters: a-z, 0-9, '.', '_' or '-'. Shows in the activity log as mcp:<name>.",
      invalidName: "Use 1-40 characters of a-z, 0-9, '.', '_' or '-'.",
      scope: "Scope",
      adminScope: "Admin (everything)",
      scopeHint: "Customer tokens reach only their subscriptions.",
      expires: "Expires",
      expiry: {
        never: "Never",
        "30d": "30 days",
        "90d": "90 days",
        "1y": "1 year",
      },
      expiresHint: "Then it is rejected like an unknown token.",
      submit: "Create token",
      duplicate: "A token with this name already exists.",
    },
    shown: {
      title: (name: string) => `Token ${name}`,
      description: "Copy it now. It is not shown again.",
      token: "Token",
      copy: "Copy",
      copied: "Copied",
      mcp: "Add to Claude Code",
      remote: "Remote CLI",
      done: "Done",
    },
    revokeDialog: {
      title: (name: string) => `Revoke ${name}?`,
      description:
        "Agents and scripts using this token lose access at once. This cannot be undone.",
      submit: "Revoke token",
    },
    setup: {
      callout: {
        lead: "Let your coding agent connect.",
        text: "One command adds this panel to Claude Code over MCP.",
        copy: "Copy command",
        copied: "Copied",
      },
      title: "Connect an agent",
      description:
        "Pick your agent, paste the snippet and replace <token> with a token (shown once when you create it), or copy the setup prompt.",
      descriptionFresh:
        "Your new token is already in the snippets and the prompt. Copy them now; it is not shown again.",
      close: "Close",
      connect: "Connect an agent",
      copyPrompt: "Copy setup prompt",
      prompt: "Setup prompt for any agent",
      agents: {
        claude: {
          name: "Claude Code",
          where:
            "Run in a terminal (add --scope user to use it in every project).",
        },
        cursor: {
          name: "Cursor",
          where:
            "Add to ~/.cursor/mcp.json (or .cursor/mcp.json in a project).",
        },
        vscode: {
          name: "VS Code",
          where:
            "Add to .vscode/mcp.json. VS Code asks for the token once and stores it, so it stays out of the file.",
        },
        codex: {
          name: "Codex CLI",
          where:
            "Add the TOML to ~/.codex/config.toml. Codex reads the token from the METRIAL_TOKEN environment variable, so export it first.",
        },
        gemini: {
          name: "Gemini CLI",
          where: "Add to ~/.gemini/settings.json.",
        },
        windsurf: {
          name: "Windsurf",
          where: "Add to ~/.codeium/windsurf/mcp_config.json.",
        },
      },
      remote: "Remote CLI (metrial remote)",
      copy: "Copy command",
      copied: "Copied",
      endpoint: "Endpoint",
    },
    account: {
      menu: "API tokens",
      title: "API tokens",
      description:
        "Your own tokens let an agent (MCP) or a script act as you. Everything they do is logged under your name.",
      add: "Create token",
      empty: "You have no tokens yet.",
      created: (date: string) => `Created ${date}`,
      lastUsed: (when: string) => `Last used ${when}`,
      neverUsed: "Never used",
      expires: (date: string) => `Expires ${date}`,
      noExpiry: "Never expires",
      expiredOn: (date: string) => `Expired ${date}`,
      revokeFor: (name: string) => `Revoke ${name}`,
      form: {
        title: "Create API token",
        description: "The token is shown once, right after it is created.",
        submit: "Create token",
      },
      shown: {
        title: (name: string) => `Token ${name}`,
        warning: "Copy it now. It is not shown again.",
        token: "Token",
        mcpHint: "Connect an agent over MCP",
        endpoint: "Endpoint",
        header: "Header",
        done: "Done",
      },
    },
  },
  tr: {
    title: "API anahtarları",
    description:
      "Anahtarlar bir ajanın (MCP) ya da uzak CLI'ın paneli kullanmasını sağlar. Müşteri anahtarı yalnızca o müşterinin aboneliklerini görür.",
    add: "Anahtar oluştur",
    connection: "Ajan bağla",
    footnote: {
      before:
        "Yönetici anahtarları tüm panele erişir; müşteri anahtarı yalnızca o müşterinin aboneliklerini görür. Ajanlar MCP ile bağlanır, ",
      link: "bağlantı bilgilerine",
      after: " bak.",
    },
    disable: "Devre dışı bırak",
    enable: "Etkinleştir",
    empty: {
      title: "Henüz anahtar yok",
      description:
        "Bir ajanın (MCP) veya uzak CLI'nin paneli kullanabilmesi için anahtar oluşturun.",
    },
    search: "Ada göre ara",
    filter: {
      scope: "Kapsam",
      customer: "Müşteri",
      status: "Durum",
      enabled: "Etkin",
      disabled: "Devre dışı",
      expired: "Süresi dolmuş",
    },
    columns: {
      name: "Ad",
      scope: "Kapsam",
      owner: "Sahibi",
      key: "Anahtar",
      created: "Oluşturulma",
      lastUsed: "Son kullanım",
      expires: "Bitiş",
      enabled: "Etkin",
    },
    expired: "Süresi doldu",
    enabledFor: (name: string) => `Etkin: ${name}`,
    admin: "Yönetici (her şey)",
    customer: (name: string) => `Müşteri: ${name}`,
    never: "Hiç",
    revoke: "İptal et",
    actionsFor: (name: string) => `${name} için işlemler`,
    created: (name: string) => `${name} anahtarı oluşturuldu`,
    revoked: (name: string) => `${name} anahtarı iptal edildi`,
    form: {
      title: "API anahtarı oluştur",
      namePlaceholder: "ör. claude-laptop",
      description:
        "Anahtar yalnızca bir kez, oluşturulduktan hemen sonra gösterilir.",
      name: "Ad",
      nameHint:
        "1-40 karakter: a-z, 0-9, '.', '_' ya da '-'. Etkinlikte mcp:<ad> olarak görünür.",
      invalidName: "a-z, 0-9, '.', '_' ya da '-' ile 1-40 karakter kullan.",
      scope: "Kapsam",
      adminScope: "Yönetici (her şey)",
      scopeHint: "Müşteri anahtarı yalnızca kendi aboneliklerine erişir.",
      expires: "Bitiş",
      expiry: {
        never: "Asla",
        "30d": "30 gün",
        "90d": "90 gün",
        "1y": "1 yıl",
      },
      expiresHint: "Sonra bilinmeyen bir anahtar gibi reddedilir.",
      submit: "Anahtar oluştur",
      duplicate: "Bu adla bir anahtar zaten var.",
    },
    shown: {
      title: (name: string) => `${name} anahtarı`,
      description: "Şimdi kopyala. Bir daha gösterilmez.",
      token: "Anahtar",
      copy: "Kopyala",
      copied: "Kopyalandı",
      mcp: "Claude Code'a ekle",
      remote: "Uzak CLI",
      done: "Tamam",
    },
    revokeDialog: {
      title: (name: string) => `${name} iptal edilsin mi?`,
      description:
        "Bu anahtarı kullanan ajanlar ve betikler erişimi hemen kaybeder. Geri alınamaz.",
      submit: "Anahtarı iptal et",
    },
    setup: {
      callout: {
        lead: "Kodlama ajanını bağla.",
        text: "Tek komut bu paneli MCP üzerinden Claude Code'a ekler.",
        copy: "Komutu kopyala",
        copied: "Kopyalandı",
      },
      title: "Ajan bağla",
      description:
        "Ajanını seç, kodu yapıştır ve <token> yerine bir anahtar koy (oluştururken bir kez gösterilir); ya da kurulum prompt'unu kopyala.",
      descriptionFresh:
        "Yeni anahtarın kodlara ve prompt'a eklendi. Şimdi kopyala; bir daha gösterilmez.",
      close: "Kapat",
      connect: "Ajan bağla",
      copyPrompt: "Kurulum prompt'unu kopyala",
      prompt: "Her ajan için kurulum prompt'u",
      agents: {
        claude: {
          name: "Claude Code",
          where:
            "Terminalde çalıştır (her projede kullanmak için --scope user ekle).",
        },
        cursor: {
          name: "Cursor",
          where:
            "~/.cursor/mcp.json dosyasına ekle (ya da projedeki .cursor/mcp.json).",
        },
        vscode: {
          name: "VS Code",
          where:
            ".vscode/mcp.json dosyasına ekle. VS Code anahtarı bir kez sorar ve saklar, dosyada durmaz.",
        },
        codex: {
          name: "Codex CLI",
          where:
            "TOML'u ~/.codex/config.toml dosyasına ekle. Codex anahtarı METRIAL_TOKEN ortam değişkeninden okur, önce onu tanımla.",
        },
        gemini: {
          name: "Gemini CLI",
          where: "~/.gemini/settings.json dosyasına ekle.",
        },
        windsurf: {
          name: "Windsurf",
          where: "~/.codeium/windsurf/mcp_config.json dosyasına ekle.",
        },
      },
      remote: "Uzak CLI (metrial remote)",
      copy: "Komutu kopyala",
      copied: "Kopyalandı",
      endpoint: "Uç nokta",
    },
    account: {
      menu: "API anahtarları",
      title: "API anahtarları",
      description:
        "Kendi anahtarların bir ajanın (MCP) ya da betiğin senin adına çalışmasını sağlar. Yaptıkları her şey senin adınla günlüğe yazılır.",
      add: "Anahtar oluştur",
      empty: "Henüz anahtarın yok.",
      created: (date: string) => `${date} tarihinde oluşturuldu`,
      lastUsed: (when: string) => `Son kullanım: ${when}`,
      neverUsed: "Hiç kullanılmadı",
      expires: (date: string) => `Bitiş: ${date}`,
      noExpiry: "Süresi dolmaz",
      expiredOn: (date: string) => `${date} tarihinde doldu`,
      revokeFor: (name: string) => `${name} anahtarını iptal et`,
      form: {
        title: "API anahtarı oluştur",
        description:
          "Anahtar yalnızca bir kez, oluşturulduktan hemen sonra gösterilir.",
        submit: "Anahtar oluştur",
      },
      shown: {
        title: (name: string) => `${name} anahtarı`,
        warning: "Şimdi kopyala. Bir daha gösterilmez.",
        token: "Anahtar",
        mcpHint: "Bir ajanı MCP ile bağla",
        endpoint: "Uç nokta",
        header: "Başlık",
        done: "Tamam",
      },
    },
  },
})
