import { FileCode2Icon } from "lucide-react"

import { cn } from "@/lib/utils"

import dockerLogo from "@/assets/logos/docker.svg"
import mariadbLogo from "@/assets/logos/mariadb.svg"
import mongoLogo from "@/assets/logos/mongodb.svg"
import mysqlLogo from "@/assets/logos/mysql.svg"
import nginxLogo from "@/assets/logos/nginx.svg"
import nodeLogo from "@/assets/logos/nodejs.svg"
import phpLogo from "@/assets/logos/php.svg"
import postgresLogo from "@/assets/logos/postgresql.svg"
import redisLogo from "@/assets/logos/redis.svg"
import wordpressLogo from "@/assets/logos/wordpress.svg"

export type Tech =
  | "wordpress"
  | "php"
  | "node"
  | "docker"
  | "postgres"
  | "mariadb"
  | "mysql"
  | "redis"
  | "mongo"
  | "nginx"
  | "static"

/** Logos drawn in dark ink get lifted in the dark theme (`.logo-lift` in index.css). */
const LOGOS: Record<
  Exclude<Tech, "static">,
  { src: string; lift?: boolean }
> = {
  wordpress: { src: wordpressLogo, lift: true },
  php: { src: phpLogo, lift: true },
  node: { src: nodeLogo, lift: true },
  docker: { src: dockerLogo },
  postgres: { src: postgresLogo },
  mariadb: { src: mariadbLogo, lift: true },
  mysql: { src: mysqlLogo, lift: true },
  redis: { src: redisLogo },
  mongo: { src: mongoLogo },
  nginx: { src: nginxLogo },
}

/** Full-colour technology logo (Devicon, MIT), decorative. */
export function TechLogo({
  tech,
  className,
}: {
  tech: Tech
  className?: string
}) {
  if (tech === "static") {
    return (
      <FileCode2Icon
        aria-hidden
        strokeWidth={1.5}
        className={cn("size-[18px] text-secondary", className)}
      />
    )
  }
  const logo = LOGOS[tech]
  return (
    <img
      src={logo.src}
      alt=""
      draggable={false}
      className={cn(
        "size-[18px] object-contain",
        logo.lift && "logo-lift",
        className
      )}
    />
  )
}
