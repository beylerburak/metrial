import { defineMessages } from "@/i18n"

export const filesMessages = defineMessages({
  en: {
    title: "Files",
    home: "Home",
    card: {
      description: "Browse, upload and edit the files of this site.",
      open: "Open file manager",
      used: (used: string, quota: string | null) =>
        quota ? `${used} of ${quota} used` : `${used} used`,
    },
    toolbar: {
      upload: "Upload",
      newFile: "New file",
      newFolder: "New folder",
      archive: "Archive",
      extract: "Extract",
      download: "Download",
      delete: "Delete",
      refresh: "Refresh",
      more: "More",
      selected: (n: number) => (n === 1 ? "1 selected" : `${n} selected`),
      clearSelection: "Clear selection",
      items: (n: number) => (n === 1 ? "1 item" : `${n} items`),
    },
    columns: {
      name: "Name",
      size: "Size",
      modified: "Modified",
      permissions: "Permissions",
    },
    selectAll: "Select all",
    selectRow: (name: string) => `Select ${name}`,
    rowActions: (name: string) => `Actions for ${name}`,
    parentFolder: "Parent folder",
    empty: {
      title: "This folder is empty",
      description: "Drop files here or use Upload.",
    },
    menu: {
      open: "Open",
      edit: "Edit",
      download: "Download",
      rename: "Rename",
      move: "Move",
      copy: "Copy",
      chmod: "Permissions",
      extract: "Extract here",
      archive: "Add to archive",
      delete: "Delete",
    },
    drop: {
      title: "Drop to upload",
      description: (folder: string) => `Files are uploaded into ${folder}.`,
    },
    usage: {
      label: "Disk usage",
      of: (used: string, quota: string) => `${used} of ${quota}`,
      unlimited: (used: string) => `${used} used`,
    },
    uploads: {
      title: "Uploads",
      done: "Done",
      failed: "Failed",
      cancelled: "Cancelled",
      waiting: "Waiting",
      retry: "Retry",
      cancel: "Cancel upload",
      dismiss: "Clear finished",
      tooLarge: (limit: string) => `Larger than the upload limit of ${limit}.`,
      overwrite: (names: string) =>
        `Replace existing files? ${names} will be overwritten.`,
      uploaded: (n: number) =>
        n === 1 ? "1 file uploaded" : `${n} files uploaded`,
    },
    dialogs: {
      newFile: {
        title: "New file",
        label: "File name",
        submit: "Create",
      },
      newFolder: {
        title: "New folder",
        label: "Folder name",
        submit: "Create",
      },
      rename: { title: "Rename", label: "New name", submit: "Rename" },
      archive: {
        title: "Create archive",
        description: (n: number) =>
          n === 1
            ? "Pack the selected item into a ZIP file in this folder."
            : `Pack ${n} items into a ZIP file in this folder.`,
        label: "Archive name",
        submit: "Create archive",
      },
      extract: {
        title: "Extract archive",
        description: "The content goes into a new folder.",
        label: "Folder name",
        submit: "Extract",
      },
      move: {
        title: "Move",
        copyTitle: "Copy",
        description: (n: number) =>
          n === 1
            ? "Choose the destination folder."
            : `Choose the destination folder for ${n} items.`,
        label: "Destination folder",
        hint: "Relative to the home folder, e.g. httpdocs/assets. Leave empty for the home folder.",
        submit: "Move",
        copySubmit: "Copy",
      },
      chmod: {
        title: "Permissions",
        description: (name: string) =>
          `Who may read, write and execute ${name}.`,
        octal: "Numeric",
        owner: "Owner",
        group: "Group",
        others: "Others",
        read: "Read",
        write: "Write",
        execute: "Execute",
        submit: "Save",
      },
      delete: {
        title: (n: number) => (n === 1 ? "Delete item" : `Delete ${n} items`),
        description:
          "Deleted files cannot be recovered. Folders are deleted with everything inside.",
        submit: "Delete",
      },
      invalidName: "Enter a name without slashes.",
      invalidMode: "Enter three octal digits, e.g. 644.",
    },
    toasts: {
      created: (name: string) => `${name} created`,
      renamed: (name: string) => `Renamed to ${name}`,
      moved: (n: number) => (n === 1 ? "Moved" : `${n} items moved`),
      copied: (n: number) => (n === 1 ? "Copied" : `${n} items copied`),
      deleted: (n: number) => (n === 1 ? "Deleted" : `${n} items deleted`),
      chmod: (mode: string) => `Permissions set to ${mode}`,
      archived: (name: string) => `${name} created`,
      extracted: (name: string) => `Extracted into ${name}`,
      saved: "Saved",
    },
    errors: {
      409: "An item with this name already exists, or the folder is not empty.",
      404: "This file or folder no longer exists.",
      quota: "Not enough disk space left in the plan.",
    },
    editor: {
      title: (name: string) => name,
      save: "Save",
      saving: "Saving…",
      saved: "Saved",
      unsaved: "Unsaved changes",
      openFull: "Open in full page",
      close: "Close",
      back: "Back to files",
      loading: "Loading editor…",
      tooLarge:
        "This file is too large for the editor (max 2 MB). Download it instead.",
      notText: "This file is not a UTF-8 text file. Download it instead.",
      leaveTitle: "Discard unsaved changes?",
      leaveDescription: "Your changes to this file will be lost.",
      leaveConfirm: "Discard",
      leaveStay: "Keep editing",
      shortcut: "Save with ⌘S / Ctrl+S",
    },
  },
  tr: {
    title: "Dosyalar",
    home: "Ana klasör",
    card: {
      description: "Bu sitenin dosyalarına göz at, yükle ve düzenle.",
      open: "Dosya yöneticisini aç",
      used: (used: string, quota: string | null) =>
        quota
          ? `${quota} alanın ${used} kadarı kullanılıyor`
          : `${used} kullanılıyor`,
    },
    toolbar: {
      items: (n: number) => `${n} öğe`,
      upload: "Yükle",
      newFile: "Yeni dosya",
      newFolder: "Yeni klasör",
      archive: "Arşivle",
      extract: "Arşivden çıkar",
      download: "İndir",
      delete: "Sil",
      refresh: "Yenile",
      more: "Diğer",
      selected: (n: number) => `${n} seçili`,
      clearSelection: "Seçimi temizle",
    },
    columns: {
      name: "Ad",
      size: "Boyut",
      modified: "Değiştirilme",
      permissions: "İzinler",
    },
    selectAll: "Tümünü seç",
    selectRow: (name: string) => `${name} öğesini seç`,
    rowActions: (name: string) => `${name} için işlemler`,
    parentFolder: "Üst klasör",
    empty: {
      title: "Bu klasör boş",
      description: "Dosyaları buraya bırak ya da Yükle'yi kullan.",
    },
    menu: {
      open: "Aç",
      edit: "Düzenle",
      download: "İndir",
      rename: "Yeniden adlandır",
      move: "Taşı",
      copy: "Kopyala",
      chmod: "İzinler",
      extract: "Buraya çıkar",
      archive: "Arşive ekle",
      delete: "Sil",
    },
    drop: {
      title: "Yüklemek için bırak",
      description: (folder: string) => `Dosyalar ${folder} klasörüne yüklenir.`,
    },
    usage: {
      label: "Disk kullanımı",
      of: (used: string, quota: string) => `${used} / ${quota}`,
      unlimited: (used: string) => `${used} kullanılıyor`,
    },
    uploads: {
      title: "Yüklemeler",
      done: "Tamamlandı",
      failed: "Başarısız",
      cancelled: "İptal edildi",
      waiting: "Sırada",
      retry: "Tekrar dene",
      cancel: "Yüklemeyi iptal et",
      dismiss: "Bitenleri temizle",
      tooLarge: (limit: string) => `${limit} yükleme sınırından büyük.`,
      overwrite: (names: string) =>
        `Mevcut dosyalar değiştirilsin mi? ${names} üzerine yazılacak.`,
      uploaded: (n: number) => `${n} dosya yüklendi`,
    },
    dialogs: {
      newFile: {
        title: "Yeni dosya",
        label: "Dosya adı",
        submit: "Oluştur",
      },
      newFolder: {
        title: "Yeni klasör",
        label: "Klasör adı",
        submit: "Oluştur",
      },
      rename: { title: "Yeniden adlandır", label: "Yeni ad", submit: "Kaydet" },
      archive: {
        title: "Arşiv oluştur",
        description: (n: number) =>
          n === 1
            ? "Seçili öğe bu klasörde bir ZIP dosyasına paketlenir."
            : `${n} öğe bu klasörde bir ZIP dosyasına paketlenir.`,
        label: "Arşiv adı",
        submit: "Arşiv oluştur",
      },
      extract: {
        title: "Arşivden çıkar",
        description: "İçerik yeni bir klasöre çıkarılır.",
        label: "Klasör adı",
        submit: "Çıkar",
      },
      move: {
        title: "Taşı",
        copyTitle: "Kopyala",
        description: (n: number) =>
          n === 1 ? "Hedef klasörü seç." : `${n} öğe için hedef klasörü seç.`,
        label: "Hedef klasör",
        hint: "Ana klasöre göre, ör. httpdocs/assets. Ana klasör için boş bırak.",
        submit: "Taşı",
        copySubmit: "Kopyala",
      },
      chmod: {
        title: "İzinler",
        description: (name: string) =>
          `${name} için okuma, yazma ve çalıştırma izinleri.`,
        octal: "Sayısal",
        owner: "Sahip",
        group: "Grup",
        others: "Diğerleri",
        read: "Okuma",
        write: "Yazma",
        execute: "Çalıştırma",
        submit: "Kaydet",
      },
      delete: {
        title: (n: number) => (n === 1 ? "Öğeyi sil" : `${n} öğeyi sil`),
        description:
          "Silinen dosyalar geri getirilemez. Klasörler içindekilerle birlikte silinir.",
        submit: "Sil",
      },
      invalidName: "Eğik çizgi içermeyen bir ad gir.",
      invalidMode: "Üç sekizlik basamak gir, ör. 644.",
    },
    toasts: {
      created: (name: string) => `${name} oluşturuldu`,
      renamed: (name: string) => `${name} olarak adlandırıldı`,
      moved: (n: number) => (n === 1 ? "Taşındı" : `${n} öğe taşındı`),
      copied: (n: number) => (n === 1 ? "Kopyalandı" : `${n} öğe kopyalandı`),
      deleted: (n: number) => (n === 1 ? "Silindi" : `${n} öğe silindi`),
      chmod: (mode: string) => `İzinler ${mode} yapıldı`,
      archived: (name: string) => `${name} oluşturuldu`,
      extracted: (name: string) => `${name} klasörüne çıkarıldı`,
      saved: "Kaydedildi",
    },
    errors: {
      409: "Bu adda bir öğe zaten var ya da klasör boş değil.",
      404: "Bu dosya ya da klasör artık yok.",
      quota: "Planda yeterli disk alanı kalmadı.",
    },
    editor: {
      title: (name: string) => name,
      save: "Kaydet",
      saving: "Kaydediliyor…",
      saved: "Kaydedildi",
      unsaved: "Kaydedilmemiş değişiklikler",
      openFull: "Tam sayfada aç",
      close: "Kapat",
      back: "Dosyalara dön",
      loading: "Düzenleyici yükleniyor…",
      tooLarge:
        "Bu dosya düzenleyici için çok büyük (en fazla 2 MB). Bunun yerine indir.",
      notText: "Bu dosya UTF-8 metin dosyası değil. Bunun yerine indir.",
      leaveTitle: "Kaydedilmemiş değişiklikler silinsin mi?",
      leaveDescription: "Bu dosyadaki değişikliklerin kaybolacak.",
      leaveConfirm: "Değişiklikleri sil",
      leaveStay: "Düzenlemeye devam et",
      shortcut: "⌘S / Ctrl+S ile kaydet",
    },
  },
})

export type FilesMessages = (typeof filesMessages)["en"]
