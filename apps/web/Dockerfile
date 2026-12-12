# The Kestrel website on Railway (service kestrel-site, root directory /apps/web).
# Builds the prerendered pages, then runs server.mjs: the pages plus the small /api.
FROM node:22-slim AS build
WORKDIR /site
RUN corepack enable && corepack prepare pnpm@10.28.0 --activate
COPY package.json pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile --ignore-workspace
COPY . .
RUN pnpm build

FROM node:22-slim
WORKDIR /site
ENV NODE_ENV=production SITE_DATA=/data PORT=8080
COPY --from=build /site/dist ./dist
COPY server.mjs ./
EXPOSE 8080
CMD ["node", "server.mjs"]
